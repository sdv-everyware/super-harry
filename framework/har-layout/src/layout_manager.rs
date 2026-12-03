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

use crate::into_taffy::IntoTaffy;
use dc_bundle::Error;
use log::{error, trace};
use squoosh::drawable::layout::Layout as SquooshLayout;
use std::collections::{HashMap, HashSet};
use taffy::prelude::{AvailableSpace, Size};
use taffy::{NodeId, TaffyTree};

/// Represents the computed layout of a single node.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ComputedLayout {
    /// The order of the node in the layout.
    pub order: i32,
    /// The width of the node.
    pub width: f32,
    /// The height of the node.
    pub height: f32,
    /// The left position of the node relative to its parent.
    pub left: f32,
    /// The top position of the node relative to its parent.
    pub top: f32,
    /// The width of the node's content.
    pub content_width: f32,
    /// The height of the node's content.
    pub content_height: f32,
}

impl ComputedLayout {
    fn from_taffy_layout(l: &taffy::prelude::Layout) -> ComputedLayout {
        ComputedLayout {
            order: l.order as i32,
            width: l.size.width,
            height: l.size.height,
            left: l.location.x,
            top: l.location.y,
            content_width: l.content_size.width,
            content_height: l.content_size.height,
        }
    }
}

/// Response object containing information about layout changes.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct LayoutChangedResponse {
    /// The state ID of the layout system after the change.
    pub layout_state: i32,
    /// A map of layout IDs to their new computed layouts for nodes that changed.
    pub changed_layouts: HashMap<i32, ComputedLayout>,
}

impl LayoutChangedResponse {
    /// Creates a response indicating no layout changes occurred.
    pub fn unchanged_with_state(layout_state: i32) -> Self {
        Self { layout_state, changed_layouts: HashMap::new() }
    }
}

// Customizations that can applied to a node
struct Customizations {
    sizes: HashMap<i32, Size<u32>>,
}
impl Customizations {
    fn new() -> Self {
        Customizations { sizes: HashMap::new() }
    }

    fn add_size(&mut self, layout_id: i32, width: u32, height: u32) {
        self.sizes.insert(layout_id, Size { width, height });
    }

    fn get_size(&self, layout_id: i32) -> Option<&Size<u32>> {
        self.sizes.get(&layout_id)
    }

    fn remove(&mut self, layout_id: &i32) {
        self.sizes.remove(layout_id);
    }
}

/// Manages the layout of a tree of nodes using Taffy.
pub struct LayoutManager {
    // taffy object that does all the layout computations
    taffy: TaffyTree<i32>,
    // node id -> Taffy layout
    layouts: HashMap<taffy::tree::NodeId, ComputedLayout>,
    // A struct that keeps track of all customizations
    customizations: Customizations,
    // Incrementing ID used to keep track of layout changes. Incremented
    // every time relayout is done
    layout_state: i32,

    // layout id -> Taffy node used to calculate layout
    layout_id_to_taffy_node: HashMap<i32, taffy::tree::NodeId>,
    // Taffy node -> layout id
    taffy_node_to_layout_id: HashMap<taffy::tree::NodeId, i32>,
    // layout id -> name
    layout_id_to_name: HashMap<i32, String>,
    // A list of root level layout IDs used to recompute layout whenever
    // something has changed
    root_layout_ids: HashSet<i32>,
    // The width of the root layout
    root_width: f32,
    // The height of the root layout
    root_height: f32,

    // A "measure" function that the layout engine calls to consult on the
    // size of an item.
    measure_func: LayoutMeasureFunc,
}

type LayoutMeasureFunc = Box<
    dyn FnMut(
            Size<Option<f32>>,
            Size<AvailableSpace>,
            NodeId,
            Option<&mut i32>,
            &taffy::Style,
        ) -> Size<f32>
        + Sync
        + Send,
>;

impl LayoutManager {
    /// Creates a new LayoutManager with the given measure function.
    pub fn new(
        mut measure_func: impl FnMut(i32, f32, f32, f32, f32) -> (f32, f32) + Sync + Send + 'static,
    ) -> Self {
        let layout_measure_func = move |size: Size<Option<f32>>,
                                        available_size: Size<AvailableSpace>,
                                        _node_id: NodeId,
                                        layout_id: Option<&mut i32>,
                                        _style: &taffy::Style|
              -> Size<f32> {
            let layout_id = if let Some(&mut id) = layout_id { id } else { return Size::ZERO };
            let width = size.width.unwrap_or(0.0);
            let height = size.height.unwrap_or(0.0);
            let available_width = match available_size.width {
                AvailableSpace::Definite(w) => w,
                AvailableSpace::MaxContent => f32::MAX,
                AvailableSpace::MinContent => 0.0,
            };
            let available_height = match available_size.height {
                AvailableSpace::Definite(h) => h,
                AvailableSpace::MaxContent => f32::MAX,
                AvailableSpace::MinContent => 0.0,
            };
            let result = measure_func(layout_id, width, height, available_width, available_height);
            Size { width: result.0, height: result.1 }
        };

        LayoutManager {
            taffy: TaffyTree::new(),
            layouts: HashMap::new(),
            customizations: Customizations::new(),
            layout_state: 0,

            layout_id_to_taffy_node: HashMap::new(),
            taffy_node_to_layout_id: HashMap::new(),
            layout_id_to_name: HashMap::new(),
            root_layout_ids: HashSet::new(),
            root_width: 500.0,  // Default to legacy value
            root_height: 500.0, // Default to legacy value
            measure_func: Box::new(layout_measure_func),
        }
    }

    fn update_layout_internal(
        &mut self,
        layout_id: i32,
        parent_layout_id: i32,
        changed: &mut HashMap<i32, ComputedLayout>,
    ) {
        let node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(node) = node {
            let layout = self.taffy.layout(*node);
            if let Ok(layout) = layout {
                let layout = ComputedLayout::from_taffy_layout(layout);
                let old_layout = self.layouts.get(node);
                let mut layout_changed = false;
                if let Some(old_layout) = old_layout {
                    if &layout != old_layout {
                        layout_changed = true;
                    }
                } else {
                    layout_changed = true;
                }

                // If a layout change is detected, add the node that changed and its parent.
                // The parent is needed because layout positioning for a child is done in the
                // parent's layout function.
                if layout_changed {
                    changed.insert(layout_id, layout.clone());
                    if parent_layout_id >= 0 {
                        if let std::collections::hash_map::Entry::Vacant(e) =
                            changed.entry(parent_layout_id)
                        {
                            if let Some(parent_node) =
                                self.layout_id_to_taffy_node.get(&parent_layout_id)
                            {
                                if let Some(parent_layout) = self.layouts.get(parent_node) {
                                    e.insert(parent_layout.clone());
                                }
                            }
                        }
                    }
                    self.layouts.insert(*node, layout);
                }
            }

            let children_result = self.taffy.children(*node);
            match children_result {
                Ok(children) => {
                    for child in children {
                        let child_layout_id = self.taffy_node_to_layout_id.get(&child);
                        if let Some(child_layout_id) = child_layout_id {
                            self.update_layout_internal(*child_layout_id, layout_id, changed);
                        }
                    }
                }
                Err(e) => {
                    error!("taffy children error: {}", e);
                }
            }
        }
    }

    // Update the layout for the specified layout_id and its children, and
    // return a hash of layouts that changed.
    fn update_layout(&mut self, layout_id: i32) -> HashMap<i32, ComputedLayout> {
        let mut changed: HashMap<i32, ComputedLayout> = HashMap::new();
        self.update_layout_internal(layout_id, -1, &mut changed);
        changed
    }

    // Get the computed layout for the given node
    /// Retrieves the computed layout for a specific node ID.
    pub fn get_node_layout(&self, layout_id: i32) -> Option<ComputedLayout> {
        let node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(node) = node {
            let layout = self.taffy.layout(*node);
            if let Ok(layout) = layout {
                return Some(ComputedLayout::from_taffy_layout(layout));
            }
        }
        None
    }

    /// Updates the children of a parent node.
    pub fn update_children(&mut self, parent_layout_id: i32, children: &[i32]) {
        if let Some(parent_node) = self.layout_id_to_taffy_node.get(&parent_layout_id) {
            let child_nodes: Vec<_> = children
                .iter()
                .filter_map(|child_id| self.layout_id_to_taffy_node.get(child_id).copied())
                .collect();
            if let Err(e) = self.taffy.set_children(*parent_node, child_nodes.as_slice()) {
                error!("error setting children! {:?}", e);
            }
        }
    }

    #[allow(clippy::too_many_arguments)]
    /// Adds or updates a style for a specific node.
    pub fn add_style(
        &mut self,
        layout_id: i32,
        parent_layout_id: i32,
        child_index: i32,
        style: SquooshLayout,
        name: String,
        use_measure_func: bool,
        fixed_width: Option<i32>,
        fixed_height: Option<i32>,
    ) -> Result<(), Error> {
        let mut node_style: taffy::style::Style = (&style).into_taffy();

        self.apply_customizations(layout_id, &mut node_style);
        self.apply_fixed_size(&mut node_style, fixed_width, fixed_height);

        let node_context = if use_measure_func { Some(layout_id) } else { None };

        let node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(node) = node {
            // We already have this view in our tree. Update its style
            if let Err(e) = self.taffy.set_style(*node, node_style) {
                error!("taffy set_style error: {}", e);
            }

            // Add the measure function.
            let _ = self.taffy.set_node_context(*node, node_context);
            return Ok(());
        }

        // This is a new view to add to our tree. Create a new node and add it
        let node = match self.taffy.new_leaf(node_style) {
            Ok(node) => node,
            Err(e) => {
                error!("taffy_new_leaf error: {}", e);
                // TODO: return a proper error.
                return Ok(());
            }
        };

        // Add the measure function.
        let _ = self.taffy.set_node_context(node, node_context);

        self.taffy_node_to_layout_id.insert(node, layout_id);
        self.layout_id_to_taffy_node.insert(layout_id, node);
        self.layout_id_to_name.insert(layout_id, name.clone());

        match self.layout_id_to_taffy_node.get(&parent_layout_id) {
            Some(parent_node) => {
                // It's not a root layout node.
                self.root_layout_ids.remove(&layout_id);

                if child_index < 0 {
                    // Don't bother inserting into the parent's child list.
                    // The caller will invoke set_children manually instead.
                } else {
                    // This has a parent node, so add it as a child
                    let children_result = self.taffy.children(*parent_node);
                    match children_result {
                        Ok(mut children) => {
                            children.insert(child_index as usize, node);
                            let set_children_result =
                                self.taffy.set_children(*parent_node, children.as_ref());
                            if let Some(e) = set_children_result.err() {
                                error!("taffy set_children error: {}", e);
                            }
                        }
                        Err(e) => {
                            error!("taffy_children error: {}", e);
                        }
                    }
                }
            }
            None => {
                // It's a root layout node.
                self.root_layout_ids.insert(layout_id);
            }
        }
        Ok(())
    }

    /// Removes a view and its subtree from the layout.
    pub fn remove_view(
        &mut self,
        layout_id: i32,
        root_layout_id: i32,
        compute_layout: bool,
    ) -> LayoutChangedResponse {
        let taffy_node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(taffy_node) = taffy_node {
            let parent = self.taffy.parent(*taffy_node);
            if let Some(parent) = parent {
                // We need to mark the parent as dirty, otherwise layout doesn't get recomputed
                // on the parent, so if this node is in middle of a list, there will be a gap.
                // This may be a bug with taffy.
                let dirty_result = self.taffy.mark_dirty(parent);
                if let Some(e) = dirty_result.err() {
                    error!("taffy dirty error: {}", e);
                }
            }
            let remove_result = self.taffy.remove(*taffy_node);
            match remove_result {
                Ok(removed_node) => {
                    // Remove from all our hashes
                    self.taffy_node_to_layout_id.remove(&removed_node);
                    self.layout_id_to_taffy_node.remove(&layout_id);
                    self.layout_id_to_name.remove(&layout_id);
                    self.root_layout_ids.remove(&layout_id);
                    self.customizations.remove(&layout_id);
                }
                Err(e) => {
                    error!("taffy remove error: {}", e);
                }
            }
        } else {
            error!("no taffy node for layout_id {}", layout_id);
        }

        if compute_layout {
            self.compute_node_layout(root_layout_id, self.root_width, self.root_height)
        } else {
            LayoutChangedResponse::unchanged_with_state(self.layout_state)
        }
    }

    /// Marks a specific node as dirty, indicating it needs layout recalculation.
    pub fn mark_dirty(&mut self, layout_id: i32) {
        if let Some(&taffy_node) = self.layout_id_to_taffy_node.get(&layout_id) {
            if let Err(e) = self.taffy.mark_dirty(taffy_node) {
                error!("taffy: mark dirty error: {}", e);
            }
        }
    }

    // Set the given node's size to a fixed value, recompute layout, and return
    // the changed nodes
    /// Sets a fixed size for a node and triggers a layout recomputation.
    pub fn set_node_size(
        &mut self,
        layout_id: i32,
        root_layout_id: i32,
        width: u32,
        height: u32,
    ) -> LayoutChangedResponse {
        let node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(node) = node {
            let result = self.taffy.style(*node);
            match result {
                Ok(style) => {
                    let mut new_style = style.clone();
                    new_style.min_size.width = taffy::prelude::Dimension::Length(width as f32);
                    new_style.min_size.height = taffy::prelude::Dimension::Length(height as f32);
                    new_style.size.width = taffy::prelude::Dimension::Length(width as f32);
                    new_style.size.height = taffy::prelude::Dimension::Length(height as f32);
                    new_style.max_size.width = taffy::prelude::Dimension::Length(width as f32);
                    new_style.max_size.height = taffy::prelude::Dimension::Length(height as f32);

                    let result = self.taffy.set_style(*node, new_style);
                    if let Some(e) = result.err() {
                        error!("taffy set_style error: {}", e);
                    } else {
                        self.customizations.add_size(layout_id, width, height);
                    }
                }
                Err(e) => {
                    error!("taffy style error: {}", e);
                }
            }
        }

        self.compute_node_layout(root_layout_id, self.root_width, self.root_height)
    }

    // Apply any customizations that have been saved for this node
    fn apply_customizations(&self, layout_id: i32, style: &mut taffy::style::Style) {
        let size = self.customizations.get_size(layout_id);
        if let Some(size) = size {
            style.min_size.width = taffy::prelude::Dimension::Length(size.width as f32);
            style.min_size.height = taffy::prelude::Dimension::Length(size.height as f32);
            style.size.width = taffy::prelude::Dimension::Length(size.width as f32);
            style.size.height = taffy::prelude::Dimension::Length(size.height as f32);
            style.max_size.width = taffy::prelude::Dimension::Length(size.width as f32);
            style.max_size.height = taffy::prelude::Dimension::Length(size.height as f32);
        }
    }

    fn apply_fixed_size(
        &self,
        style: &mut taffy::style::Style,
        fixed_width: Option<i32>,
        fixed_height: Option<i32>,
    ) {
        if let Some(fixed_width) = fixed_width {
            style.min_size.width = taffy::prelude::Dimension::Length(fixed_width as f32);
        }
        if let Some(fixed_height) = fixed_height {
            style.min_size.height = taffy::prelude::Dimension::Length(fixed_height as f32);
        }
    }

    // Compute the layout on the node with the given layout_id. This should always be
    // a root level node.
    /// Computes the layout for a root node with the specified dimensions.
    pub fn compute_node_layout(
        &mut self,
        layout_id: i32,
        width: f32,
        height: f32,
    ) -> LayoutChangedResponse {
        self.compute_node_layout_untracked(layout_id, width, height);
        let changed_layouts = self.update_layout(layout_id);
        LayoutChangedResponse { layout_state: self.layout_state, changed_layouts }
    }

    /// Computes the layout for a root node as `compute_node_layout` does, without the walk
    /// over every node that collects which layouts changed: for a caller that reads the
    /// layouts it needs with `get_node_layout`. The next `compute_node_layout` reports what
    /// changed since the last one.
    pub fn compute_node_layout_untracked(&mut self, layout_id: i32, width: f32, height: f32) {
        self.root_width = width;
        self.root_height = height;
        trace!("compute_node_layout {}", layout_id);
        let node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(node) = node {
            let result = self.taffy.compute_layout_with_measure(
                *node,
                Size {
                    height: AvailableSpace::Definite(height),
                    width: AvailableSpace::Definite(width),
                },
                &mut self.measure_func,
            );
            if let Some(e) = result.err() {
                error!("compute_node_layout_internal: compute_layoute error: {}", e);
            }
        }
        self.layout_state += 1;
    }

    /// Prints the layout tree for debugging purposes.
    pub fn print_layout(self, layout_id: i32, print_func: fn(String) -> ()) {
        self.print_layout_recurse(layout_id, "".to_string(), print_func);
    }

    fn print_layout_recurse(&self, layout_id: i32, space: String, print_func: fn(String) -> ()) {
        let layout_node = self.layout_id_to_taffy_node.get(&layout_id);
        if let Some(layout_node) = layout_node {
            let layout = self.taffy.layout(*layout_node);
            if let Ok(layout) = layout {
                let name_result = self.layout_id_to_name.get(&layout_id);
                if let Some(name) = name_result {
                    print_func(format!("{}Node {} {}:", space, name, layout_id));
                    print_func(format!("  {}{:?}", space, layout));
                }

                let children_result = self.taffy.children(*layout_node);
                if let Ok(children) = children_result {
                    for child in children {
                        let layout_id = self.taffy_node_to_layout_id.get(&child);
                        if let Some(child_layout_id) = layout_id {
                            self.print_layout_recurse(
                                *child_layout_id,
                                format!("{}  ", space),
                                print_func,
                            );
                        }
                    }
                }
            }
        }
    }

    /// Print the layout tree as an HTML document. This is useful for debugging layout issues --
    /// either to compare against a browser's rendition of the same flexbox tree, or to use the
    /// browser's inspector to quickly try changing values as a rapid debug tool.
    pub fn print_layout_as_html(self, layout_id: i32, print_func: fn(String) -> ()) {
        let root_node_id = if let Some(node_id) = self.layout_id_to_taffy_node.get(&layout_id) {
            *node_id
        } else {
            return;
        };
        crate::debug::print_tree_as_html(&self.taffy, root_node_id, print_func);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use squoosh::drawable::layout::{Dimension, LayoutSize};

    #[test]
    fn test_layout_manager_basic() {
        let mut manager = LayoutManager::new(|_, width, height, _, _| (width, height));

        let root_id = 1;
        let child_id = 2;

        let root_style = SquooshLayout {
            size: LayoutSize { width: Dimension::Points(100.0), height: Dimension::Points(100.0) },
            ..Default::default()
        };

        let child_style = SquooshLayout {
            size: LayoutSize { width: Dimension::Points(50.0), height: Dimension::Points(50.0) },
            ..Default::default()
        };

        // Add root
        manager
            .add_style(root_id, -1, 0, root_style, "root".to_string(), false, None, None)
            .expect("Failed to add root");

        // Add child
        manager
            .add_style(child_id, root_id, 0, child_style, "child".to_string(), false, None, None)
            .expect("Failed to add child");

        // Compute layout
        let response = manager.compute_node_layout(root_id, 500.0, 500.0);

        // Check if layout changed
        assert!(!response.changed_layouts.is_empty());

        // Verify root layout
        let root_layout = manager.get_node_layout(root_id).expect("Root layout not found");
        assert_eq!(root_layout.width, 100.0);
        assert_eq!(root_layout.height, 100.0);

        // Verify child layout
        let child_layout = manager.get_node_layout(child_id).expect("Child layout not found");
        assert_eq!(child_layout.width, 50.0);
        assert_eq!(child_layout.height, 50.0);
    }

    #[test]
    fn test_compute_node_layout_untracked_leaves_the_changes_to_the_next_compute() {
        let mut manager = LayoutManager::new(|_, width, height, _, _| (width, height));
        let (root_id, child_id) = (1, 2);
        let style = |side: f32| SquooshLayout {
            size: LayoutSize { width: Dimension::Points(side), height: Dimension::Points(side) },
            ..Default::default()
        };
        manager
            .add_style(root_id, -1, 0, style(100.0), "root".to_string(), false, None, None)
            .expect("Failed to add root");
        manager
            .add_style(child_id, root_id, 0, style(50.0), "child".to_string(), false, None, None)
            .expect("Failed to add child");

        // The layout is computed and can be read.
        manager.compute_node_layout_untracked(root_id, 500.0, 500.0);
        assert_eq!(manager.get_node_layout(root_id).expect("Root layout not found").width, 100.0);
        assert_eq!(manager.get_node_layout(child_id).expect("Child layout not found").width, 50.0);

        // Which layouts changed was not collected: the next compute that collects reports both
        // nodes, and nothing after that. Each compute is a new layout state.
        let response = manager.compute_node_layout(root_id, 500.0, 500.0);
        assert_eq!(response.changed_layouts.len(), 2);
        assert_eq!(response.layout_state, 2);
        assert!(manager.compute_node_layout(root_id, 500.0, 500.0).changed_layouts.is_empty());
    }

    #[test]
    fn test_remove_view() {
        let mut manager = LayoutManager::new(|_, width, height, _, _| (width, height));
        let root_id = 1;
        let child_id = 2;

        // Setup: Root with one child
        let root_style = SquooshLayout {
            size: LayoutSize { width: Dimension::Points(100.0), height: Dimension::Points(100.0) },
            ..Default::default()
        };
        manager
            .add_style(root_id, -1, 0, root_style, "root".to_string(), false, None, None)
            .unwrap();

        let child_style = SquooshLayout {
            size: LayoutSize { width: Dimension::Points(50.0), height: Dimension::Points(50.0) },
            ..Default::default()
        };
        manager
            .add_style(child_id, root_id, 0, child_style, "child".to_string(), false, None, None)
            .unwrap();

        manager.compute_node_layout(root_id, 500.0, 500.0);
        assert!(manager.get_node_layout(child_id).is_some());

        // Action: Remove child
        manager.remove_view(child_id, root_id, true);

        // Assert: Child layout should be gone
        assert!(manager.get_node_layout(child_id).is_none());
        // Root should still exist
        assert!(manager.get_node_layout(root_id).is_some());
    }

    #[test]
    fn test_set_node_size() {
        let mut manager = LayoutManager::new(|_, width, height, _, _| (width, height));
        let root_id = 1;

        // Setup: Root 100x100
        let root_style = SquooshLayout {
            size: LayoutSize { width: Dimension::Points(100.0), height: Dimension::Points(100.0) },
            ..Default::default()
        };
        manager
            .add_style(root_id, -1, 0, root_style, "root".to_string(), false, None, None)
            .unwrap();
        manager.compute_node_layout(root_id, 500.0, 500.0);

        let layout = manager.get_node_layout(root_id).unwrap();
        assert_eq!(layout.width, 100.0);
        assert_eq!(layout.height, 100.0);

        // Action: Resize to 200x200
        manager.set_node_size(root_id, root_id, 200, 200);

        // Assert: Size updated
        let new_layout = manager.get_node_layout(root_id).unwrap();
        assert_eq!(new_layout.width, 200.0);
        assert_eq!(new_layout.height, 200.0);
    }
}
