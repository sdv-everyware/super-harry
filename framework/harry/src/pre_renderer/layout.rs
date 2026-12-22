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

use crate::pre_renderer::pass_timing;
use crate::pre_renderer::patch::PatchedNodes;
use crate::text_helper::TextHelper;
use customizations::render_customizations::RenderCustomizations;
use dc_bundle::geometry::Size;
use har_layout::{ComputedLayout as Layout, LayoutManager};
use squoosh::conversion::get_customized_children;
use squoosh::drawable::bounds::Rect;
use squoosh::drawable::drawable::Drawable;
use squoosh::drawable::style::Style;
use squoosh::view::SquooshView;
use std::collections::HashMap;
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
    pub(crate) layout_to_view: Arc<Mutex<HashMap<i32, MeasurableView>>>,
    /// The helper the measure callback measures text with, shared with the callback so a
    /// later frame can lay changed texts out with its own customizations (`relayout_texts`).
    measure_helper: Arc<Mutex<TextHelper>>,
    /// The size the root was laid out with.
    root_size: (f32, f32),
    /// The layout ID of the next node that comes in.
    next_layout_id: i32,
}

/// A struct to hold data needed to measure a view.
pub struct MeasurableView {
    /// The name of the view.
    pub name: String,
    /// The drawable content of the view.
    pub drawable: Drawable,
    /// The style applied to the view.
    pub style: Style,
    /// The unique id of the view from Design Compose.
    pub unique_id: u32,
    /// The customizations of the list item the view is in: its text comes from there, so the
    /// text is measured with it (not with the text of the design).
    subtree_customization: Option<Arc<RenderCustomizations>>,
}

const ROOT_LAYOUT_ID: i32 = 0;

/// Adds `view` and what is in it to the layout manager, under the node `parent_layout_id`.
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
    is_inside_baseline_row: bool,
) {
    let my_id: i32 = *id;
    *id += 1;

    // Adds the given layout ID and the relevant data from the given View
    // to the layout_to_view map.
    fn add_to_map(
        my_id: i32,
        view: &SquooshView,
        map: &mut Arc<Mutex<HashMap<i32, MeasurableView>>>,
        is_inside_baseline_row: bool,
        subtree_customization: Option<Arc<RenderCustomizations>>,
    ) {
        let map = &mut map.lock().expect("Failed to get access to layout map");
        let name = view.node_name().to_string();
        let drawable = view.drawable().clone();
        let mut style = view.style().clone();
        let unique_id = view.unique_id();

        // Automatically promote vertical alignment style inside baseline rows
        if is_inside_baseline_row {
            style.text_align_vertical =
                squoosh::drawable::text::TextAlignVertical::Baseline;
        }

        log::trace!("Assign my_id: {my_id} - unique_id: {unique_id} to name: {name}");
        map.insert(
            my_id,
            MeasurableView { name, drawable, style, unique_id, subtree_customization },
        );
    }

    // Store a mapping from View unique_id to layout id so we can look it up later
    // Please ensure that we're inserting the customization where necessary.
    log::trace!(
        "Adding view with name {}, ID {}, as layout ID {} to layout",
        view.node_name(),
        view.unique_id(),
        my_id
    );
    view_to_layout.insert(view.unique_id(), my_id);

    match view.drawable() {
        Drawable::Text { .. } | Drawable::StyledText { .. } => {
            // Store a representation of the Text view in the layout
            // map so it can be referenced in a measurement callback.
            add_to_map(
                my_id,
                view,
                layout_to_view,
                is_inside_baseline_row,
                text_helper.subtree_customization(),
            );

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

            let current_is_baseline = matches!(
                view.style().layout.align_items,
                squoosh::drawable::layout::AlignItems::Baseline
            );
            let next_baseline_context = is_inside_baseline_row || current_is_baseline;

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
                    next_baseline_context,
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
        let timing = pass_timing::layout_starts();
        const INVALID_LAYOUT_ID: i32 = -1;
        let mut next_layout_id = ROOT_LAYOUT_ID;
        visit_layout(
            root,
            &mut layout_manager,
            &mut next_layout_id,
            INVALID_LAYOUT_ID,
            INVALID_LAYOUT_ID,
            &mut view_to_layout,
            &mut layout_to_view,
            &text_helper,
            false,
        );

        let visited = pass_timing::layout_part_done(timing);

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
        // Untracked: a layout is read where it is needed, nobody asks which ones changed.
        layout_manager.compute_node_layout_untracked(ROOT_LAYOUT_ID, root_width, root_height);
        pass_timing::layout_done("the whole tree", view_to_layout.len(), timing, visited);

        DynamicLayout {
            layout_manager,
            view_to_layout,
            layout_to_view,
            measure_helper,
            root_size: (root_width, root_height),
            next_layout_id,
        }
    }

    /// Follows `patch_tree`: the nodes it took out of the tree leave the layout, those it put
    /// into `root` come in, and a node that went or came back gets its new display. What
    /// changes is computed with the next `relayout_texts`; the layout of everything else is
    /// kept.
    pub(crate) fn patch(
        &mut self,
        root: &SquooshView,
        patched: &PatchedNodes,
        text_helper: &TextHelper,
    ) {
        for before in patched.replaced.values() {
            for child in before.children() {
                self.remove_subtree(child);
            }
        }
        self.patch_node(root, patched, text_helper, false);
    }

    fn remove_subtree(&mut self, view: &SquooshView) {
        if let Some(layout_id) = self.view_to_layout.remove(&view.unique_id()) {
            self.layout_manager.remove_view(layout_id, ROOT_LAYOUT_ID, false);
            if let Ok(mut map) = self.layout_to_view.lock() {
                map.remove(&layout_id);
            }
        }
        for child in view.children() {
            self.remove_subtree(child);
        }
    }

    /// Walks to the patched nodes with what `visit_layout` hands down on its way to them.
    fn patch_node(
        &mut self,
        view: &SquooshView,
        patched: &PatchedNodes,
        text_helper: &TextHelper,
        is_inside_baseline_row: bool,
    ) {
        let id = view.unique_id();
        let Some(&layout_id) = self.view_to_layout.get(&id) else {
            log::warn!("no layout for the patched node {id}");
            return;
        };
        if patched.shown_or_gone.contains(&id) {
            let is_text =
                matches!(view.drawable(), Drawable::Text { .. } | Drawable::StyledText { .. });
            // The manager has the node: only its style is set.
            let _ = self.layout_manager.add_style(
                layout_id,
                -1,
                -1,
                view.style().layout.clone(),
                view.node_name().to_string(),
                is_text,
                None,
                None,
            );
        }
        let replaced = patched.replaced.contains_key(&id);
        let is_baseline = matches!(
            view.style().layout.align_items,
            squoosh::drawable::layout::AlignItems::Baseline
        );
        let baseline_context = is_inside_baseline_row || is_baseline;
        let view_customization = text_helper.base_customizations().get(view.node_name());
        for (index, (child, item)) in
            get_customized_children(view, view_customization).enumerate()
        {
            if !replaced && !patched.on_path.contains(&child.unique_id()) {
                continue;
            }
            let mut child_text_helper = text_helper.clone();
            if let Some(customizations) = item {
                child_text_helper.enter_customized_subtree(customizations);
            }
            if replaced {
                visit_layout(
                    child,
                    &mut self.layout_manager,
                    &mut self.next_layout_id,
                    layout_id,
                    index as i32,
                    &mut self.view_to_layout,
                    &mut self.layout_to_view,
                    &child_text_helper,
                    baseline_context,
                );
            } else {
                self.patch_node(child, patched, &child_text_helper, baseline_context);
            }
        }
    }

    /// `apply_to_view` for the nodes that `patch_tree` put into `view`, and for what is in a
    /// node that went or came back: the animation pass leaves out what is gone, and a
    /// transition that starts when it is back starts from the bounds it had meanwhile.
    pub(crate) fn apply_to_patched(&self, view: &mut SquooshView, patched: &PatchedNodes) {
        if patched.shown_or_gone.contains(&view.unique_id()) {
            self.apply_to_view(view);
            return;
        }
        let replaced = patched.replaced.contains_key(&view.unique_id());
        for child in view.children_mut() {
            if replaced {
                self.apply_to_view(child);
            } else if patched.on_path.contains(&child.unique_id()) {
                self.apply_to_patched(child, patched);
            }
        }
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
        let timing = pass_timing::layout_starts();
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
        let visited = pass_timing::layout_part_done(timing);
        let (width, height) = self.root_size;
        self.layout_manager.compute_node_layout_untracked(ROOT_LAYOUT_ID, width, height);
        pass_timing::layout_done("changed texts", changed.len(), timing, visited);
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
            let measuring = pass_timing::layout_starts();
            let item_helper;
            let text_helper = if view.subtree_customization.is_some() {
                item_helper =
                    text_helper.with_subtree_customization(view.subtree_customization.clone());
                &item_helper
            } else {
                &*text_helper
            };
            let measured = text_helper.measure_view_size(
                view.unique_id,
                &view.name,
                &view.drawable,
                &view.style,
                available_width,
                available_height,
            );
            pass_timing::text_measured(measuring);
            if let Some(size) = measured {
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
        }
    }

    /// Apply the computed layout to the SquooshView tree.
    pub fn apply_to_view(&self, view: &mut SquooshView) {
        if let Some(layout_id) = self.view_to_layout.get(&view.unique_id()) {
            if let Some(layout) = self.layout_manager.get_node_layout(*layout_id) {
                let bounds = Rect::new(layout.left, layout.top, layout.width, layout.height);
                view.set_layout_bounds(bounds);
            }

            if let Ok(map) = self.layout_to_view.lock() {
                if let Some(measurable) = map.get(layout_id) {
                    if matches!(
                        measurable.style.text_align_vertical,
                        squoosh::drawable::text::TextAlignVertical::Baseline
                    ) {
                        view.style_mut().text_align_vertical =
                            squoosh::drawable::text::TextAlignVertical::Baseline;
                    }
                }
            }
        }
        for child in view.children_mut() {
            self.apply_to_view(child);
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::pre_renderer::test_utils::tests::MockLocalizedContentProvider;
    use display_list::DisplayListAppearance;
    use har_platform_api::looper::{LayoutHelper, TextMeasurement};
    use squoosh::drawable::bounds::Size as DcSize;

    /// Measures a text as 10 px per character, so the width tells which text was measured.
    pub(crate) struct CharWidthLayoutHelper;

    thread_local! {
        /// The texts the helpers of this thread, that is of this test, measured.
        static MEASURED: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    impl CharWidthLayoutHelper {
        /// The texts the helpers of this test measured so far.
        pub(crate) fn measured() -> u32 {
            MEASURED.with(std::cell::Cell::get)
        }
    }

    impl LayoutHelper for CharWidthLayoutHelper {
        unsafe fn load_font(
            &mut self,
            _: Vec<har_platform_api::graphics::FontInfo>,
            _: &'static [u8],
        ) -> Result<(), har_platform_api::error::Error> {
            Ok(())
        }

        fn loaded_fonts(
            &self,
        ) -> Result<
            std::collections::HashSet<har_platform_api::graphics::FontInfo>,
            har_platform_api::error::Error,
        > {
            Ok(std::collections::HashSet::new())
        }

        fn measure_appearance(
            &self,
            appearance: &DisplayListAppearance,
        ) -> Result<Option<TextMeasurement>, har_platform_api::error::Error> {
            let DisplayListAppearance::Text { text, .. } = appearance else { return Ok(None) };
            MEASURED.with(|measured| measured.set(measured.get() + 1));
            Ok(Some(TextMeasurement {
                size: DcSize::new(10.0 * text.chars().count() as f32, 20.0),
                baseline: 0.0,
            }))
        }
    }

    fn measure(subtree_customization: Option<Arc<RenderCustomizations>>) -> f32 {
        let text_helper = TextHelper::new(
            RenderCustomizations::new(),
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(Arc::new(Mutex::new(CharWidthLayoutHelper))),
            Arc::new(Mutex::new(HashMap::new())),
        );
        let mut layout_to_view = Arc::new(Mutex::new(HashMap::new()));
        layout_to_view.lock().unwrap().insert(
            1,
            MeasurableView {
                name: "label".to_string(),
                // the text of the design
                drawable: Drawable::Text { content: " ".to_string(), res_name: None },
                style: Style::default(),
                unique_id: 1,
                subtree_customization,
            },
        );
        let measure_func =
            DynamicLayout::create_measure_func(&Arc::new(Mutex::new(text_helper)), &mut layout_to_view);
        measure_func(1, 0.0, 0.0, f32::MAX, 100.0).0
    }

    fn text_helper(customizations: RenderCustomizations) -> TextHelper {
        TextHelper::new(
            customizations,
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(Arc::new(Mutex::new(CharWidthLayoutHelper))),
            Arc::new(Mutex::new(HashMap::new())),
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
            .drawable(Drawable::Shape { shape: squoosh::drawable::shape::Shape::Rect { is_mask: false } })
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
        assert_eq!(layout.get_layout(3).unwrap().left, 50.0, "the second text moved behind 'hello'");
    }

    #[test]
    fn test_a_layout_compute_collects_no_changed_layouts() {
        /// How many layouts the manager says have changed, when it is asked.
        fn collected(layout: &mut DynamicLayout) -> usize {
            let (width, height) = layout.root_size;
            let response = layout.layout_manager.compute_node_layout(ROOT_LAYOUT_ID, width, height);
            response.changed_layouts.len()
        }
        let mut root = row_of_two_texts();
        let mut layout = DynamicLayout::compute(&root, &text_helper(RenderCustomizations::new()));
        // A layout is read where it is needed and nobody asks which ones changed, so the
        // compute did not walk every node to find out: the first one who asks is told.
        assert_ne!(collected(&mut layout), 0, "the first layout was not collected");
        assert_eq!(collected(&mut layout), 0, "collected now");

        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("first", "hello");
        root.children_mut().next().unwrap().set_text("hello".to_string());
        layout.relayout_texts(&[(2, None)], &text_helper(customizations));
        assert_ne!(collected(&mut layout), 0, "nor was the layout of the changed text");
    }

    #[test]
    fn test_relayout_texts_changes_no_baseline_alignment() {
        use squoosh::drawable::layout::AlignItems;
        use squoosh::drawable::text::TextAlignVertical;
        let on_baseline = |row: &SquooshView| -> Vec<bool> {
            let aligned = |text: &SquooshView| {
                matches!(text.style().text_align_vertical, TextAlignVertical::Baseline)
            };
            row.children().iter().map(aligned).collect()
        };
        let mut root = row_of_two_texts();
        assert_eq!(on_baseline(&root), [false, false], "the texts of the design");
        root.style_mut().layout.align_items = AlignItems::Baseline;
        let mut layout = DynamicLayout::compute(&root, &text_helper(RenderCustomizations::new()));
        layout.apply_to_view(&mut root);
        assert_eq!(on_baseline(&root), [true, true], "the full layout aligns them");

        let mut customizations = RenderCustomizations::new();
        customizations.set_text_content("first", "hello");
        root.children_mut().next().unwrap().set_text("hello".to_string());
        layout.relayout_texts(&[(2, None)], &text_helper(customizations));

        // A frame that only lays texts out again does not write the layout into the tree.
        // Nothing is lost: the tree keeps the alignment, and writing would give the same.
        assert_eq!(on_baseline(&root), [true, true]);
        let mut written = root.clone();
        layout.apply_to_view(&mut written);
        assert_eq!(on_baseline(&written), on_baseline(&root));
    }

    #[test]
    fn test_text_in_list_item_is_measured_with_the_item_text() {
        let mut item = RenderCustomizations::new();
        item.set_text_content("label", "hello");
        assert_eq!(measure(Some(Arc::new(item))), 50.0, "the item's text, 5 characters");
        assert_eq!(measure(None), 10.0, "outside a list item: the text of the design");
    }
}
