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

use crate::text_helper::TextHelper;
use customizations::render_customizations::RenderCustomizations;
use dc_bundle::geometry::Size;
use har_layout::{ComputedLayout as Layout, LayoutManager};
use squoosh::conversion::get_customized_children;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::drawable::Drawable;
use squoosh::drawable::style::Style;
use squoosh::view::SquooshView;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use std::sync::Mutex;

/// A struct which helps to compute layouts using Design Compose layout management.
pub struct DynamicLayout {
    // A design compose layout manager.
    layout_manager: LayoutManager,
    /// A mapping from design compose View `unique_id` members to layout IDs in the manager.
    view_to_layout: HashMap<u32, i32>,
    /// The text views by layout ID, read by the measure callback; kept so that
    /// `relayout_texts` can tell the callback which list item a changed text is in.
    layout_to_view: Arc<Mutex<HashMap<i32, MeasurableView>>>,
    /// The helper the measure callback measures text with, shared with the callback so a
    /// later frame can lay changed texts out with its own customizations (`relayout_texts`).
    measure_helper: Arc<Mutex<TextHelper>>,
    /// The size the root was laid out with.
    root_size: (f32, f32),
    /// The next layout ID to give out.
    next_layout_id: i32,
    /// How often the layout manager computed this layout. It counts that in an i32 too
    /// (`layout_state`), see `is_spent`.
    computes: u64,
    /// Whether two views of the tree have the same `unique_id` (two instances swapped with
    /// one variant share the IDs of its views): `view_to_layout` knows one of them only, so
    /// the layout cannot follow a tree that is updated in place (`update_subtrees`).
    has_shared_ids: bool,
}

/// A struct to hold data needed to measure a view.
pub struct MeasurableView {
    /// The name of the view.
    name: String,
    /// The drawable content of the view.
    drawable: Drawable,
    /// The style applied to the view.
    style: Style,
    /// The customizations of the list item the view is in: its text comes from there, so the
    /// text is measured with it (not with the text of the design).
    subtree_customization: Option<Arc<RenderCustomizations>>,
}

/// A view whose subtree was built again in a tree that is updated in place, for
/// `DynamicLayout::update_subtrees`.
#[derive(Debug, Default)]
pub struct UpdatedSubtree {
    /// The `unique_id`s of the views the subtree lost: its former children that are not
    /// kept, and what was below them.
    pub lost: Vec<u32>,
    /// The `unique_id`s of the children the view kept.
    pub kept: HashSet<u32>,
}

const ROOT_LAYOUT_ID: i32 = 0;
const INVALID_LAYOUT_ID: i32 = -1;

/// Adds `view` and its subtree to the layout manager: `id` is the next layout ID to give
/// out, `child_index` the place among the children of `parent_layout_id` (negative: the
/// caller sets the children of the parent itself). `shared_ids` is set when a view has the
/// `unique_id` of a view that is in the layout already.
#[allow(clippy::too_many_arguments)]
fn visit_layout(
    view: &SquooshView,
    manager: &mut LayoutManager,
    id: &mut i32,
    parent_layout_id: i32,
    child_index: i32,
    view_to_layout: &mut HashMap<u32, i32>,
    layout_to_view: &mut Arc<Mutex<HashMap<i32, MeasurableView>>>,
    text_helper: &TextHelper,
    shared_ids: &mut bool,
) {
    let my_id: i32 = *id;
    *id += 1;

    // Adds the given layout ID and the relevant data from the given View
    // to the layout_to_view map.
    fn add_to_map(
        my_id: i32,
        view: &SquooshView,
        map: &mut Arc<Mutex<HashMap<i32, MeasurableView>>>,
        subtree_customization: Option<Arc<RenderCustomizations>>,
    ) {
        let map = &mut map.lock().expect("Failed to get access to layout map");
        let name = view.node_name().to_string();
        let drawable = view.drawable().clone();
        let style = view.style().clone();
        log::trace!("Assign my_id: {my_id} - unique_id: {} to name: {name}", view.unique_id());
        map.insert(my_id, MeasurableView { name, drawable, style, subtree_customization });
    }

    // Store a mapping from View unique_id to layout id so we can look it up later
    // Please ensure that we're inserting the customization where necessary.
    log::trace!(
        "Adding view with name {}, ID {}, as layout ID {} to layout",
        view.node_name(),
        view.unique_id(),
        my_id
    );
    if view_to_layout.insert(view.unique_id(), my_id).is_some() {
        *shared_ids = true;
    }

    match view.drawable() {
        Drawable::Text { .. } | Drawable::StyledText { .. } => {
            // Store a representation of the Text view in the layout
            // map so it can be referenced in a measurement callback.
            add_to_map(my_id, view, layout_to_view, text_helper.subtree_customization());

            let native_layout = view.style().layout.clone();

            // Errors are logged, but add_style always returns Ok(())
            let _ = manager.add_style(
                my_id,
                parent_layout_id,
                child_index,
                native_layout,
                view.node_name().to_string(),
                true,
                None,
                None,
            );
        }
        _ => {
            // Add this View to the LayoutManager, but don't use the measurement
            // function on it, as its size doesn't depend on its own content
            // (though it may vary with the content of its children).
            let native_layout = view.style().layout.clone();

            let _ = manager.add_style(
                my_id,
                parent_layout_id,
                child_index,
                native_layout,
                view.node_name().to_string(),
                false,
                None,
                None,
            );

            let base_customizations = text_helper.base_customizations();
            let view_customization = base_customizations.get(view.node_name());

            // Visit the layouts of each of this container's children.
            for (new_child_index, (child, child_customization)) in
                get_customized_children(view, view_customization).enumerate()
            {
                // TODO(b/460154248): Optimization: Avoid recursive cloning of TextHelper.
                // We clone here to avoid holding a mutable borrow on text_helper while
                // iterating over children derived from it.
                let mut child_text_helper = text_helper.clone();

                // When a list item provides customization, override the global
                // customization set.
                if let Some(customizations) = child_customization {
                    child_text_helper.enter_customized_subtree(customizations);
                }

                visit_layout(
                    child,
                    manager,
                    id,
                    my_id,
                    new_child_index.try_into().unwrap(),
                    view_to_layout,
                    layout_to_view,
                    &child_text_helper,
                    shared_ids,
                );
            }
        }
    }
}

/// A helper to compute dynamic layouts using Design Compose LayoutManager (v0.25.0+)
impl DynamicLayout {
    /// Instantiate a new dynamic layout based on the current document Root node.
    /// This does a full re-computation of the entire layout tree without caching.
    ///
    /// # Arguments
    ///
    /// * `root` - The root `SquooshView` of the tree to layout.
    /// * `text_helper` - Helper for measuring text nodes during layout computation.
    ///
    /// # Returns
    ///
    /// A new `DynamicLayout` instance containing the computed layout information for the tree.
    #[tracing::instrument(skip_all)]
    pub fn compute(root: &SquooshView, text_helper: &TextHelper) -> Self {
        // Map from View.unique_id to layout ID, primarily used for looking up
        // layout parameters for rendering.
        let mut view_to_layout = HashMap::new();

        // Map from layout ID to MeasurableView, used only during initial calculation of
        // layouts.  This map is needed to help service the measurement callback below.
        // We wrap it in an Arc/Mutex to be able to access it both here and in
        // the LayoutManager (which may run in a different thread).
        let mut layout_to_view = Arc::new(Mutex::new(HashMap::<i32, MeasurableView>::new()));
        let measure_helper = Arc::new(Mutex::new(text_helper.clone()));
        let text_helper = text_helper.clone();
        // Create a closure to pass to the LayoutManager to assist with measuring views.
        let measure_func = Self::create_measure_func(&measure_helper, &mut layout_to_view);

        // Create the LayoutManager using the measurement closure above.
        let mut layout_manager = LayoutManager::new(measure_func);

        // Start by visiting the root View.
        let mut next_layout_id = ROOT_LAYOUT_ID;
        let mut has_shared_ids = false;
        visit_layout(
            root,
            &mut layout_manager,
            &mut next_layout_id,
            INVALID_LAYOUT_ID,
            INVALID_LAYOUT_ID,
            &mut view_to_layout,
            &mut layout_to_view,
            &text_helper,
            &mut has_shared_ids,
        );

        // Extract root dimensions to pass to layout manager.
        // We default to 500.0 to match legacy hardcoded behavior if size is missing,
        // but ideally this should be the window size.
        let root_size = root.style().node_size;
        let (root_width, root_height) = if root_size.width > 0.0 && root_size.height > 0.0 {
            (root_size.width, root_size.height)
        } else {
            (500.0, 500.0)
        };

        // Now that everything has been added to the layout, we can compute it from the root down.
        // untracked: the layouts are read with get_node_layout, nobody asks which changed
        layout_manager.compute_node_layout_untracked(ROOT_LAYOUT_ID, root_width, root_height);

        DynamicLayout {
            layout_manager,
            view_to_layout,
            layout_to_view,
            measure_helper,
            root_size: (root_width, root_height),
            next_layout_id,
            computes: 1,
            has_shared_ids,
        }
    }

    /// Whether this layout has given out half the range of its layout IDs, or was computed
    /// half as many times as an i32 counts: both only grow while a layout follows its tree
    /// (`relayout_texts`, `update_subtrees`). A new layout (`compute`) starts both over,
    /// long before an overflow would end the process.
    pub(crate) fn is_spent(&self) -> bool {
        const HALF: i32 = i32::MAX / 2;
        self.next_layout_id > HALF || self.computes > HALF as u64
    }

    /// For tests: makes the layout spent (`is_spent`).
    #[cfg(test)]
    pub(crate) fn spend(&mut self) {
        self.next_layout_id = i32::MAX / 2 + 1;
    }

    /// Lays the tree out again after only texts changed, in place: `changed` names the text
    /// nodes whose content is new (already set in the tree) with the customizations of the
    /// list item each is in (None outside items), `text_helper` carries the new
    /// customizations. The changed nodes are measured again and taffy recomputes them and
    /// their ancestors; the layout of everything else is kept.
    pub fn relayout_texts(
        &mut self,
        changed: &[(u32, Option<Arc<RenderCustomizations>>)],
        text_helper: &TextHelper,
    ) {
        if let Ok(mut helper) = self.measure_helper.lock() {
            *helper = text_helper.clone();
        }
        for (unique_id, scope) in changed {
            let Some(layout_id) = self.view_to_layout.get(unique_id) else {
                log::warn!("relayout_texts: no layout for node {unique_id}");
                continue;
            };
            if let Ok(mut map) = self.layout_to_view.lock() {
                if let Some(measurable) = map.get_mut(layout_id) {
                    measurable.subtree_customization = scope.clone();
                }
            }
            self.layout_manager.mark_dirty(*layout_id);
        }
        let (width, height) = self.root_size;
        self.layout_manager.compute_node_layout_untracked(ROOT_LAYOUT_ID, width, height);
        self.computes += 1;
    }

    /// Whether two views of the tree share a `unique_id`: the layout cannot follow such a
    /// tree when it is updated in place (`update_subtrees`).
    pub fn has_shared_ids(&self) -> bool {
        self.has_shared_ids
    }

    /// Brings the layout in step with a tree that was updated in place (`updated` by
    /// `unique_id`): a view the tree lost leaves the layout, a new one is added as `compute`
    /// adds it, a kept one keeps its layout node, and the layout is computed again. Only
    /// what changed and what depends on it is laid out, the rest of the layout is kept.
    ///
    /// `text_helper` carries the customizations of the frame, as for `compute`.
    ///
    /// Returns false when the layout cannot follow the tree: two views share a `unique_id`,
    /// or `updated` names a view that is not in the layout. The layout must not be used
    /// then, the caller computes a new one (`compute`).
    pub fn update_subtrees(
        &mut self,
        root: &SquooshView,
        updated: &HashMap<u32, UpdatedSubtree>,
        text_helper: &TextHelper,
    ) -> bool {
        if self.has_shared_ids {
            return false;
        }
        if let Ok(mut helper) = self.measure_helper.lock() {
            *helper = text_helper.clone();
        }
        // The views the tree lost leave first: a new view may have the `unique_id` of one of
        // them (a view swapped with a variant it had before).
        for unique_id in updated.values().flat_map(|subtree| &subtree.lost) {
            let Some(layout_id) = self.view_to_layout.remove(unique_id) else {
                log::warn!("update_subtrees: no layout for the lost view {unique_id}");
                return false;
            };
            if let Ok(mut map) = self.layout_to_view.lock() {
                map.remove(&layout_id);
            }
            self.layout_manager.remove_view(layout_id, ROOT_LAYOUT_ID, false);
        }
        let mut left = updated.len();
        let followed = self.update_visit(root, None, updated, text_helper, &mut left);
        if !followed || left != 0 || self.has_shared_ids {
            log::warn!(
                "update_subtrees: the layout cannot follow the tree ({left} updated view(s) \
                 not found, shared ids: {})",
                self.has_shared_ids
            );
            return false;
        }
        let (width, height) = self.root_size;
        self.layout_manager.compute_node_layout_untracked(ROOT_LAYOUT_ID, width, height);
        self.computes += 1;
        true
    }

    /// Looks for the views of `updated` in `view` and its subtree and brings the layout of
    /// each in step with its new children. `scope` is the customizations of the list item
    /// `view` is in, `left` counts the updated views not found yet. False when the layout
    /// cannot follow the tree.
    fn update_visit(
        &mut self,
        view: &SquooshView,
        scope: Option<&RenderCustomizations>,
        updated: &HashMap<u32, UpdatedSubtree>,
        text_helper: &TextHelper,
        left: &mut usize,
    ) -> bool {
        if *left == 0 {
            return true;
        }
        let view_customization = text_helper.base_customizations().get(view.node_name());
        let Some(subtree) = updated.get(&view.unique_id()) else {
            for (child, child_customization) in get_customized_children(view, view_customization) {
                let child_scope = child_customization.or(scope);
                if !self.update_visit(child, child_scope, updated, text_helper, left) {
                    return false;
                }
            }
            return true;
        };
        *left -= 1;
        let Some(&layout_id) = self.view_to_layout.get(&view.unique_id()) else {
            return false;
        };
        // A text is a leaf of the layout, measured by its content: it has no subtree to update.
        if matches!(view.drawable(), Drawable::Text { .. } | Drawable::StyledText { .. }) {
            return false;
        }
        // The view itself stays where it is in its parent, with the style it has now (another
        // variant has another one).
        let _ = self.layout_manager.add_style(
            layout_id,
            INVALID_LAYOUT_ID,
            INVALID_LAYOUT_ID,
            view.style().layout.clone(),
            view.node_name().to_string(),
            false,
            None,
            None,
        );
        let mut children = Vec::with_capacity(view.children().len());
        for (child, child_customization) in get_customized_children(view, view_customization) {
            let child_scope = child_customization.or(scope);
            if subtree.kept.contains(&child.unique_id()) {
                // A kept child keeps its layout node; a view inside it may be updated too.
                let Some(&child_layout_id) = self.view_to_layout.get(&child.unique_id()) else {
                    return false;
                };
                children.push(child_layout_id);
                if !self.update_visit(child, child_scope, updated, text_helper, left) {
                    return false;
                }
                continue;
            }
            let mut child_text_helper = text_helper.clone();
            if let Some(customizations) = child_scope {
                child_text_helper.enter_customized_subtree(customizations);
            }
            children.push(self.next_layout_id);
            visit_layout(
                child,
                &mut self.layout_manager,
                &mut self.next_layout_id,
                layout_id,
                INVALID_LAYOUT_ID,
                &mut self.view_to_layout,
                &mut self.layout_to_view,
                &child_text_helper,
                &mut self.has_shared_ids,
            );
        }
        self.layout_manager.update_children(layout_id, &children);
        true
    }

    fn create_measure_func(
        measure_helper: &Arc<Mutex<TextHelper>>,
        layout_to_view: &mut Arc<Mutex<HashMap<i32, MeasurableView>>>,
    ) -> impl Fn(i32, f32, f32, f32, f32) -> (f32, f32) {
        let measure_helper = measure_helper.clone();
        let measure_layout_to_view = layout_to_view.clone();
        let measure_func = move |layout_id: i32,
                                 width: f32,
                                 height: f32,
                                 available_width: f32,
                                 available_height: f32|
              -> (f32, f32) {
            let Ok(layout_to_view) = measure_layout_to_view.lock() else {
                log::error!("Unable to access layout map while trying to measure");
                return (width, height);
            };
            let Some(view) = layout_to_view.get(&layout_id) else {
                log::error!("Unable to find view with layout id {}", layout_id);
                return (width, height);
            };
            log::trace!(
                "Calling measure_view_size for view {:?} with width: {width}, height: {height}, \
                available_width: {available_width}, available_height: {available_height}",
                view.name
            );

            let Ok(text_helper) = measure_helper.lock() else {
                log::error!("Unable to access the text helper while trying to measure");
                return (width, height);
            };
            // A text in a list item: look its content up in the item's customizations, as
            // generation does when it draws it.
            let item_helper;
            let text_helper = if view.subtree_customization.is_some() {
                item_helper =
                    text_helper.with_subtree_customization(view.subtree_customization.clone());
                &item_helper
            } else {
                &*text_helper
            };
            if let Some(size) = text_helper.measure_view_size(
                &view.name,
                &view.drawable,
                &view.style,
                available_width,
                available_height,
            ) {
                log::trace!("Measured: {:?} ({}, {})", view.name, size.width, size.height);
                (size.width, size.height)
            } else {
                log::trace!("Unable to measure size of view {}", view.name);
                (width, height)
            }
        };
        measure_func
    }

    /// Given a View's `unique_id`, fetch the pre-computed layout
    pub fn get_layout(&self, unique_id: u32) -> Option<Layout> {
        if let Some(layout_id) = self.view_to_layout.get(&unique_id) {
            self.layout_manager.get_node_layout(*layout_id)
        } else {
            log::warn!("Layout for node with ID {} not found", unique_id);
            None
        }
    }

    /// Set the bound size of a node and re-compute affected layouts.
    pub fn set_node_size(&mut self, unique_id: u32, size: Size) {
        if let Some(layout_id) = self.view_to_layout.get(&unique_id) {
            self.layout_manager.set_node_size(
                *layout_id,
                ROOT_LAYOUT_ID,
                size.width as u32,
                size.height as u32,
            );
            self.computes += 1;
        }
    }

    /// Apply the computed layout to the SquooshView tree.
    pub fn apply_to_view(&self, view: &mut SquooshView) {
        super::pass_timing::node_laid();
        if let Some(layout) = self.get_layout(view.unique_id()) {
            let bounds = Rect::new(layout.left, layout.top, layout.width, layout.height);
            view.set_layout_bounds(bounds);
        }
        for child in view.children_mut() {
            self.apply_to_view(child);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::{
        CharWidthLayoutHelper, MockLocalizedContentProvider,
    };
    use squoosh::drawable::bounds::Size as DcSize;

    fn measure(subtree_customization: Option<Arc<RenderCustomizations>>) -> f32 {
        let text_helper = TextHelper::new(
            RenderCustomizations::new(),
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(Arc::new(Mutex::new(CharWidthLayoutHelper))),
        );
        let mut layout_to_view = Arc::new(Mutex::new(HashMap::new()));
        layout_to_view.lock().unwrap().insert(
            1,
            MeasurableView {
                name: "label".to_string(),
                // the text of the design
                drawable: Drawable::Text { content: " ".to_string(), res_name: None },
                style: Style::default(),
                subtree_customization,
            },
        );
        let measure_func = DynamicLayout::create_measure_func(
            &Arc::new(Mutex::new(text_helper)),
            &mut layout_to_view,
        );
        measure_func(1, 0.0, 0.0, f32::MAX, 100.0).0
    }

    fn text_helper(customizations: RenderCustomizations) -> TextHelper {
        TextHelper::new(
            customizations,
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(Arc::new(Mutex::new(CharWidthLayoutHelper))),
        )
    }

    /// A row of two hug texts: the layout of the second follows the width of the first.
    fn row_of_two_texts() -> SquooshView {
        use squoosh::drawable::layout::{Dimension, FlexDirection};
        use squoosh::view::SquooshViewBuilder;
        let text = |name: &str, id: u32| {
            let mut style = Style::default();
            style.layout.size.width = Dimension::Auto;
            style.layout.size.height = Dimension::Auto;
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Text { content: "a".to_string(), res_name: None })
                .style(style)
                .build()
        };
        let mut row = Style::default();
        row.layout.flex_direction = FlexDirection::Row;
        row.layout.size.width = Dimension::Points(500.0);
        row.layout.size.height = Dimension::Points(40.0);
        row.node_size = DcSize::new(500.0, 40.0);
        SquooshViewBuilder::new()
            .node_name("row".into())
            .unique_id(1)
            .drawable(Drawable::Shape {
                shape: squoosh::drawable::shape::Shape::Rect { is_mask: false },
            })
            .style(row)
            .children(vec![text("first", 2), text("second", 3)])
            .build()
    }

    #[test]
    fn test_relayout_texts_moves_the_neighbour_like_a_full_layout() {
        let mut root = row_of_two_texts();
        let mut layout = DynamicLayout::compute(&root, &text_helper(RenderCustomizations::new()));
        assert_eq!(layout.get_layout(3).unwrap().left, 10.0, "'a' is 10 px wide");

        // the app sets a longer text on the first node: set in the tree, laid out again in place
        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("first", "hello");
        root.children_mut().next().unwrap().set_text("hello".to_string());
        layout.relayout_texts(&[(2, None)], &text_helper(customizations.clone()));

        let full = DynamicLayout::compute(&root, &text_helper(customizations));
        for id in [1, 2, 3] {
            assert_eq!(layout.get_layout(id), full.get_layout(id), "node {id}: as a full layout");
        }
        assert_eq!(
            layout.get_layout(3).unwrap().left,
            50.0,
            "the second text moved behind 'hello'"
        );
    }

    #[test]
    fn test_text_in_list_item_is_measured_with_the_item_text() {
        let mut item = RenderCustomizations::new();
        item.set_text_content("label", "hello");
        assert_eq!(measure(Some(Arc::new(item))), 50.0, "the item's text, 5 characters");
        assert_eq!(measure(None), 10.0, "outside a list item: the text of the design");
    }
}
