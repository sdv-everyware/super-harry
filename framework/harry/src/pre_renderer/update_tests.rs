/*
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

//! A frame that updates the resolved tree in place draws what a frame draws that builds the
//! tree again. Every test renders one sequence of frames both ways and compares the display
//! lists frame by frame.

use crate::pre_render_cache::{customization_hashes, PreRenderCache};
use crate::pre_renderer::test_utils::tests::{
    new_component_info, CharWidthLayoutHelper, MockLocalizedContentProvider, TestRepositoryHelper,
};
use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::{
    DisplayState, ListCustomization, ListItem, NodeSelector, RenderCustomizations,
};
use customizations::{AnimationOverride, AnimationSpec, ExternalImageContent, UpdatePolicy};
use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use dc_bundle::variable::VariableMap;
use display_list::{DisplayList, DisplayListAppearance};
use harry_animation::animations::Animations;
use harry_animation::api::RepeatType;
use harry_animation::smooth_animation::{Easing, SmoothAnimation};
use squoosh::drawable::bounds::Size as DcSize;
use squoosh::drawable::drawable::Drawable;
use squoosh::drawable::layout::{Dimension, FlexDirection};
use squoosh::drawable::shape::Shape;
use squoosh::drawable::style::Style;
use squoosh::repository::SquooshVariantRepository;
use squoosh::view::{SquooshView, SquooshViewBuilder};
use squoosh::view_params::SquooshViewParams;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

/// The drawable of the boxes: a rectangle.
const RECT: Drawable = Drawable::Shape { shape: Shape::Rect { is_mask: false } };

// Every view of the design starts with the parameters a view of a converted design starts with
// (opacity 0, no bounds: SquooshViewParams::initial), so that a view a tree updated in place
// keeps can be told from a view of a new tree.

/// A box of a fixed size.
fn fixed(name: &str, id: u32, width: f32, height: f32) -> SquooshViewBuilder {
    let mut style = Style { opacity: 1.0, ..Style::default() };
    style.layout.size.width = Dimension::Points(width);
    style.layout.size.height = Dimension::Points(height);
    style.node_size = DcSize::new(width, height);
    SquooshViewBuilder::new()
        .node_name(name.into())
        .unique_id(id)
        .layout_params(SquooshViewParams::initial(&style, &RECT))
        .drawable(RECT)
        .style(style)
}

/// A column of a fixed width that is as high as its children.
fn column(name: &str, id: u32, width: f32) -> SquooshViewBuilder {
    let mut style = Style { opacity: 1.0, ..Style::default() };
    style.layout.flex_direction = FlexDirection::Column;
    style.layout.size.width = Dimension::Points(width);
    style.layout.size.height = Dimension::Auto;
    SquooshViewBuilder::new()
        .node_name(name.into())
        .unique_id(id)
        .layout_params(SquooshViewParams::initial(&style, &RECT))
        .drawable(RECT)
        .style(style)
}

/// A text as wide as its content (10 px a character, `CharWidthLayoutHelper`).
fn text(name: &str, id: u32, content: &str) -> SquooshView {
    let mut style = Style { opacity: 1.0, ..Style::default() };
    style.layout.size.width = Dimension::Auto;
    style.layout.size.height = Dimension::Auto;
    let drawable = Drawable::Text { content: content.to_string(), res_name: None };
    SquooshViewBuilder::new()
        .node_name(name.into())
        .unique_id(id)
        .layout_params(SquooshViewParams::initial(&style, &drawable))
        .drawable(drawable)
        .style(style)
        .build()
}

/// The design of the tests:
///
/// ```text
/// Root (column, 500 x 500)
///   Header   100 x 50
///   Panel    an instance of PanelSet: step=a (A), step=b (A, B, Caption)
///   Panel2   an instance of PanelSet
///   List     a column; its rows are RowSet state=default (40 high) or state=selected (60 high),
///            each with a Label and a Mark (an instance of MarkSet: on=false, on=true)
///   Outer    a column; its rows are Group: a column with a list Mid, whose rows are Leaf: a
///            column with a list Inner, whose rows are Dot (10 x 10)
///   Footer   100 x 20
/// ```
fn design() -> (DesignComposeDefinition, SquooshVariantRepository) {
    let doc = DesignComposeDefinition {
        variable_map: protobuf::MessageField::some(VariableMap::default()),
        ..Default::default()
    };
    let mut repository = SquooshVariantRepository::new(None);

    let panel = |name: &str, id: u32| {
        column(name, id, 200.0)
            .component_info(Some(new_component_info("panel", name, "PanelSet", None)))
            .variant(Some("step=a".to_string()))
            .children(vec![fixed("A", id * 10, 100.0, 30.0).build()])
            .build()
    };
    let mut root_style = Style { opacity: 1.0, ..Style::default() };
    root_style.layout.flex_direction = FlexDirection::Column;
    root_style.layout.size.width = Dimension::Points(500.0);
    root_style.layout.size.height = Dimension::Points(500.0);
    root_style.node_size = DcSize::new(500.0, 500.0);
    let root = SquooshViewBuilder::new()
        .node_name("Root".into())
        .unique_id(1)
        .layout_params(SquooshViewParams::initial(&root_style, &RECT))
        .drawable(RECT)
        .style(root_style)
        .children(vec![
            fixed("Header", 2, 100.0, 50.0).build(),
            panel("Panel", 3),
            panel("Panel2", 6),
            column("List", 4, 300.0)
                .children(vec![fixed("Placeholder", 40, 300.0, 10.0).build()])
                .build(),
            column("Outer", 7, 300.0).build(),
            fixed("Footer", 5, 100.0, 20.0).build(),
        ])
        .build();
    repository.insert(NodeQuery::name("Root").encode(), root);

    // the nested lists: a list in every row of a list in every row of a list
    let with_list = |name: &str, id: u32, list: &str, list_id: u32| {
        column(name, id, 300.0).children(vec![column(list, list_id, 300.0).build()]).build()
    };
    repository.insert(NodeQuery::name("Group").encode(), with_list("Group", 600, "Mid", 601));
    repository.insert(NodeQuery::name("Leaf").encode(), with_list("Leaf", 610, "Inner", 611));
    repository.insert(NodeQuery::name("Dot").encode(), fixed("Dot", 620, 10.0, 10.0).build());

    repository.add_variant(
        "PanelSet",
        "step=a",
        column("PanelA", 100, 200.0)
            .variant(Some("step=a".to_string()))
            .children(vec![fixed("A", 101, 100.0, 30.0).build()])
            .build(),
    );
    repository.add_variant(
        "PanelSet",
        "step=b",
        column("PanelB", 110, 200.0)
            .variant(Some("step=b".to_string()))
            .children(vec![
                fixed("A", 111, 150.0, 40.0).build(),
                fixed("B", 112, 50.0, 40.0).build(),
                text("Caption", 113, "b"),
            ])
            .build(),
    );
    for (state, height, id) in [("default", 40.0, 200), ("selected", 60.0, 210)] {
        let mark = fixed("Mark", id + 2, 10.0, 10.0)
            .component_info(Some(new_component_info("mark", "Mark", "MarkSet", None)))
            .variant(Some("on=false".to_string()))
            .build();
        let mut row = fixed("Row", id, 300.0, height)
            .variant(Some(format!("state={state}")))
            .children(vec![text("Label", id + 1, "label"), mark])
            .build();
        row.style_mut().layout.flex_direction = FlexDirection::Row;
        repository.add_variant("RowSet", &format!("state={state}"), row);
    }
    repository.add_variant(
        "MarkSet",
        "on=false",
        fixed("MarkOff", 300, 10.0, 10.0).variant(Some("on=false".to_string())).build(),
    );
    repository.add_variant(
        "MarkSet",
        "on=true",
        fixed("MarkOn", 301, 20.0, 20.0).variant(Some("on=true".to_string())).build(),
    );
    (doc, repository)
}

/// The rows of the list: (item id, state, label).
fn rows(rows: &[(&str, &str, &str)]) -> ListCustomization {
    ListCustomization::new(
        rows.iter()
            .map(|(id, state, label)| {
                let mut item = RenderCustomizations::new();
                item.set_text_content("Label", *label);
                ListItem::new(
                    id.to_string(),
                    label.to_string(),
                    NodeSelector::component_variant("RowSet", format!("state={state}")),
                    item,
                )
            })
            .collect(),
    )
}

/// The customizations of a frame: the panel's step and the list's rows.
fn screen(step: &str, list: &[(&str, &str, &str)]) -> RenderCustomizations {
    let mut customizations = RenderCustomizations::new();
    customizations.set_override("Panel", format!("step={step}"));
    customizations.set_list_override("List", rows(list));
    customizations
}

fn animated(duration_ms: u64) -> AnimationOverride {
    AnimationOverride::Custom(AnimationSpec::new(
        None,
        Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(duration_ms),
            RepeatType::NoRepeat,
            Easing::Linear,
        )),
    ))
}

/// What a display list draws, entry by entry. A picture is told by its place only: its id is
/// the unique id of a view and its hash covers drawn versions, and both are other numbers in
/// a tree built again.
fn drawn(dl: &DisplayList) -> Vec<String> {
    dl.iter()
        .map(|entry| match &entry.appearance {
            DisplayListAppearance::BeginPicture { .. } => {
                format!("BeginPicture {:?} {:?}", entry.name, entry.absolute_bounds)
            }
            DisplayListAppearance::EndPicture { .. } => {
                format!("EndPicture {:?} {:?}", entry.name, entry.absolute_bounds)
            }
            _ => format!("{entry:?}"),
        })
        .collect()
}

/// One renderer state: a design, its repository and the cache of its frames.
struct Run {
    doc: DesignComposeDefinition,
    repository: SquooshVariantRepository,
    cache: PreRenderCache,
    start: Instant,
}

impl Run {
    fn new(start: Instant) -> Self {
        let (doc, repository) = design();
        Self { doc, repository, cache: PreRenderCache::default(), start }
    }

    /// Renders a frame with `customizations` at `at_ms` after the start: what it draws and
    /// when it asks for the next frame.
    fn frame(
        &mut self,
        customizations: &RenderCustomizations,
        at_ms: u64,
    ) -> (Vec<String>, UpdatePolicy) {
        let (dl, next_update) = self.render(customizations, at_ms);
        (drawn(&dl), next_update)
    }

    /// Renders a frame with `customizations` at `at_ms` after the start: its display list and
    /// when it asks for the next frame.
    fn render(
        &mut self,
        customizations: &RenderCustomizations,
        at_ms: u64,
    ) -> (DisplayList, UpdatePolicy) {
        let mut prerenderer = PreRenderer::new(
            self.start + Duration::from_millis(at_ms),
            &self.doc,
            &None,
            None,
            customizations.clone(),
            None,
            Arc::new(Mutex::new(MockLocalizedContentProvider)),
            Some(Arc::new(Mutex::new(CharWidthLayoutHelper))),
            &mut self.repository,
        );
        prerenderer.render("Root", &mut self.cache, vec![])
    }
}

/// Renders `frames` (customizations, time in ms) twice and asserts that both draw the same,
/// frame by frame: once as they are, so that the tree is updated in place where it can be,
/// and once so that every structural change builds the tree again. Returns the run that
/// rendered them as they are.
fn assert_draws_as_a_tree_built_again(frames: &[(RenderCustomizations, u64)]) -> Run {
    let start = Instant::now();
    let mut as_they_are = Run::new(start);
    let mut built_again = Run::new(start);
    let mut structural_changes = 0;
    let mut last_structural = None;
    for (index, (customizations, at_ms)) in frames.iter().enumerate() {
        let structural = customization_hashes(customizations).structural;
        if last_structural.is_some_and(|last| last != structural) {
            structural_changes += 1;
        }
        last_structural = Some(structural);
        // A node that is gone is a change the tree does not take in place; one that is in
        // no tree changes nothing else. It comes and goes with every structural change.
        let mut forced = customizations.clone();
        if structural_changes % 2 == 1 {
            forced.set_display("NoSuchNode", DisplayState::Gone);
        }
        let (in_place, in_place_update) = as_they_are.frame(customizations, *at_ms);
        let (again, again_update) = built_again.frame(&forced, *at_ms);
        let difference = in_place.iter().zip(&again).position(|(a, b)| a != b);
        assert!(
            difference.is_none() && in_place.len() == again.len(),
            "frame {index} at {at_ms} ms: {} entries in place, {} built again, the first \
             difference at {:?}:\n in place:    {}\n built again: {}",
            in_place.len(),
            again.len(),
            difference,
            difference.map(|at| in_place[at].as_str()).unwrap_or("-"),
            difference.map(|at| again[at].as_str()).unwrap_or("-"),
        );
        assert!(
            in_place_update == again_update,
            "frame {index} at {at_ms} ms: the next frame asked for in place and built again \
             differ"
        );
        assert_eq!(
            views_without_bounds(&as_they_are),
            views_without_bounds(&built_again),
            "frame {index} at {at_ms} ms: views without layout bounds"
        );
    }
    assert_eq!(
        built_again.cache.trees_built,
        structural_changes + 1,
        "the other run built its tree again on every structural change"
    );
    as_they_are
}

/// The names of the views of the run's tree that have no layout bounds. A tree built again
/// gives every view its bounds, also a view that is not drawn.
fn views_without_bounds(run: &Run) -> Vec<String> {
    fn visit(view: &SquooshView, names: &mut Vec<String>) {
        if view.layout_params().bounds().is_none() {
            names.push(view.node_name().to_string());
        }
        for child in view.children() {
            visit(child, names);
        }
    }
    let mut names = Vec::new();
    if let Some(tree) = &run.cache.tree {
        visit(tree, &mut names);
    }
    names
}

/// A list of `ids` whose items all clone the node `node` and have the customizations `item`.
fn simple_list(ids: &[&str], node: &str, item: &RenderCustomizations) -> ListCustomization {
    ListCustomization::new(
        ids.iter()
            .map(|id| {
                ListItem::new(
                    id.to_string(),
                    id.to_string(),
                    NodeSelector::simple_node(node),
                    item.clone(),
                )
            })
            .collect(),
    )
}

/// The nested lists: two Groups in Outer, `mid` Leafs in every Mid, `inner` Dots in every
/// Inner. `first` sets customizations in the first Group's item.
fn nested(
    mid: &[&str],
    inner: &[&str],
    first: impl Fn(&mut RenderCustomizations),
) -> RenderCustomizations {
    let mut customizations = screen("a", &TWO_ROWS);
    let mut first_item = RenderCustomizations::new();
    first(&mut first_item);
    let groups = ListCustomization::new(vec![
        ListItem::new("g1".into(), "g1".into(), NodeSelector::simple_node("Group"), first_item),
        ListItem::new(
            "g2".into(),
            "g2".into(),
            NodeSelector::simple_node("Group"),
            RenderCustomizations::new(),
        ),
    ]);
    customizations.set_list_override("Outer", groups);
    customizations.set_list_override("Mid", simple_list(mid, "Leaf", &RenderCustomizations::new()));
    customizations
        .set_list_override("Inner", simple_list(inner, "Dot", &RenderCustomizations::new()));
    customizations
}

const TWO_ROWS: [(&str, &str, &str); 2] = [("1", "default", "one"), ("2", "default", "two")];

#[test]
fn test_another_variant_is_taken_in_place() {
    let run = assert_draws_as_a_tree_built_again(&[
        (screen("a", &TWO_ROWS), 0),
        (screen("b", &TWO_ROWS), 16),
        (screen("b", &TWO_ROWS), 32),
        (screen("a", &TWO_ROWS), 48),
        (screen("b", &TWO_ROWS), 64),
    ]);
    assert_eq!(run.cache.trees_built, 1, "the tree was built once and updated since");
}

#[test]
fn test_other_list_items_are_taken_in_place() {
    let run = assert_draws_as_a_tree_built_again(&[
        (screen("a", &TWO_ROWS), 0),
        // a third row
        (screen("a", &[TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")]), 16),
        // the second row is selected: it is higher, the third row and the footer move
        (screen("a", &[TWO_ROWS[0], ("2", "selected", "two"), ("3", "default", "three")]), 32),
        // another order
        (screen("a", &[("3", "default", "three"), ("2", "selected", "two"), TWO_ROWS[0]]), 48),
        // one row is left
        (screen("a", &[("2", "default", "two")]), 64),
        // no row
        (screen("a", &[]), 80),
        (screen("a", &TWO_ROWS), 96),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_list_keeps_the_rows_that_did_not_change() {
    let start = Instant::now();
    let mut run = Run::new(start);
    run.frame(&screen("a", &TWO_ROWS), 0);
    let before = run.cache.next_list_item_uid;

    run.frame(&screen("a", &[TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")]), 16);
    assert_eq!(run.cache.trees_built, 1);
    assert_eq!(
        run.cache.next_list_item_uid - before,
        3,
        "one row was cloned: a Row, its Label and its Mark"
    );

    // another text in a kept row: no view is cloned
    let before = run.cache.next_list_item_uid;
    run.frame(&screen("a", &[("1", "default", "uno"), TWO_ROWS[1], ("3", "default", "three")]), 32);
    assert_eq!(run.cache.next_list_item_uid, before);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_text_and_a_structure_change_in_one_frame() {
    let run = assert_draws_as_a_tree_built_again(&[
        (screen("a", &TWO_ROWS), 0),
        // the first row says something longer, the second one is selected
        (screen("a", &[("1", "default", "a longer text"), ("2", "selected", "two")]), 16),
        // the panel's step changes and both rows say something else
        (screen("b", &[("1", "default", "x"), ("2", "selected", "y")]), 32),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_variant_inside_every_row_is_taken_in_place() {
    let marked = |on: bool, list: &[(&str, &str, &str)]| {
        let mut customizations = screen("a", list);
        customizations.set_override("Mark", format!("on={on}"));
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (marked(false, &TWO_ROWS), 0),
        // the mark of every row is swapped
        (marked(true, &TWO_ROWS), 16),
        // a new row gets the mark as the kept rows have it
        (marked(true, &[TWO_ROWS[0], TWO_ROWS[1], ("3", "selected", "three")]), 32),
        // the mark and the list change in one frame
        (marked(false, &[TWO_ROWS[1], ("3", "selected", "three")]), 48),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_customizations_reach_a_subtree_built_again() {
    let customized = |step: &str| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_text_content("Caption", "a caption");
        customizations.set_display("B", DisplayState::Gone);
        customizations.set_opacity("A", 0.5);
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (customized("a"), 0),
        (customized("b"), 16),
        (customized("a"), 32),
        (customized("b"), 48),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_an_animated_variant_change_runs_as_in_a_tree_built_again() {
    let animated_screen = |step: &str| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_animation_override("Panel", animated(100));
        customizations.set_animation_override("A", animated(100));
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (animated_screen("a"), 0),
        (animated_screen("a"), 16),
        // the change, the animation half way, at its end, after it
        (animated_screen("b"), 32),
        (animated_screen("b"), 82),
        (animated_screen("b"), 132),
        (animated_screen("b"), 148),
        // a change in the middle of the next animation
        (animated_screen("a"), 200),
        (animated_screen("a"), 250),
        (animated_screen("b"), 260),
        (animated_screen("b"), 300),
        (animated_screen("b"), 400),
        (animated_screen("b"), 416),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_an_animated_list_change_runs_as_in_a_tree_built_again() {
    let animated_screen = |list: &[(&str, &str, &str)]| {
        let mut customizations = screen("a", list);
        customizations.set_animation_override("List", animated(100));
        customizations
    };
    let three = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")];
    let run = assert_draws_as_a_tree_built_again(&[
        (animated_screen(&TWO_ROWS), 0),
        (animated_screen(&three), 16),
        (animated_screen(&three), 66),
        (animated_screen(&three), 116),
        (animated_screen(&three), 132),
        (animated_screen(&[TWO_ROWS[1]]), 200),
        (animated_screen(&[TWO_ROWS[1]]), 250),
        (animated_screen(&[TWO_ROWS[1]]), 350),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_subtree_built_again_while_it_is_not_drawn() {
    let hidden = |step: &str, opacity: f32| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_opacity("Panel", opacity);
        customizations.set_animation_override("Panel", animated(100));
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (hidden("a", 1.0), 0),
        (hidden("a", 0.0), 16),
        // the step changes twice while the panel is not drawn
        (hidden("b", 0.0), 32),
        (hidden("a", 0.0), 48),
        (hidden("b", 0.0), 64),
        // the panel shows
        (hidden("b", 1.0), 80),
        (hidden("b", 1.0), 130),
        (hidden("a", 1.0), 146),
        (hidden("a", 1.0), 300),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

/// The content hashes of a display list's pictures, in their order: a recorded picture is
/// drawn again as long as its hash stays.
fn picture_hashes(dl: &DisplayList) -> Vec<u64> {
    dl.iter()
        .filter_map(|entry| match entry.appearance {
            DisplayListAppearance::BeginPicture { content_hash, .. } => Some(content_hash),
            _ => None,
        })
        .collect()
}

#[test]
fn test_an_external_image_that_comes_and_goes_keeps_the_tree() {
    // a zone on a node of the first level, which is a picture of its own, and on a node
    // inside such a picture (as a zone in a sheet's card): A is in both panels, so in two
    // pictures
    for (node, pictures_with_it) in [("Header", 1), ("A", 2)] {
        let zone = |on: bool| {
            let mut customizations = screen("a", &TWO_ROWS);
            if on {
                customizations
                    .set_external_image(node, ExternalImageContent { tag: "#zone".into() });
            }
            customizations
        };
        let start = Instant::now();
        let mut run = Run::new(start);
        let mut pictures = Vec::new();
        for (index, (customizations, at_ms)) in
            [(zone(false), 0), (zone(true), 16), (zone(false), 32)].iter().enumerate()
        {
            let (dl, _) = run.render(customizations, *at_ms);
            let (alone, _) = Run::new(start).render(customizations, *at_ms);
            assert_eq!(drawn(&dl), drawn(&alone), "{node}, frame {index}: as a tree built for it");
            let with_zone = drawn(&dl).iter().any(|entry| entry.contains("#zone"));
            assert_eq!(with_zone, index == 1, "{node}, frame {index}: the zone's entry");
            pictures.push(picture_hashes(&dl));
        }
        assert_eq!(run.cache.trees_built, 1, "{node}: the zone builds no tree");
        let recorded_again =
            pictures[0].iter().zip(&pictures[1]).filter(|(before, with)| before != with).count();
        assert_eq!(
            recorded_again, pictures_with_it,
            "{node}: the pictures with it are recorded again"
        );
        assert_eq!(pictures[0], pictures[2], "{node}: and without it, as before");
    }
}

#[test]
fn test_a_change_of_another_kind_builds_the_tree_again() {
    let gone = |gone: bool| {
        let mut customizations = screen("a", &TWO_ROWS);
        if gone {
            customizations.set_display("Header", DisplayState::Gone);
        }
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[(gone(false), 0), (gone(true), 16)]);
    assert_eq!(run.cache.trees_built, 2, "a node that is gone");

    // the design's own views come back only with a tree built again
    let mut no_step = RenderCustomizations::new();
    no_step.set_list_override("List", rows(&TWO_ROWS));
    let run = assert_draws_as_a_tree_built_again(&[(screen("b", &TWO_ROWS), 0), (no_step, 16)]);
    assert_eq!(run.cache.trees_built, 2, "a variant that is no more");

    let mut no_list = RenderCustomizations::new();
    no_list.set_override("Panel", "step=a");
    let run = assert_draws_as_a_tree_built_again(&[(screen("a", &TWO_ROWS), 0), (no_list, 16)]);
    assert_eq!(run.cache.trees_built, 2, "a list that is no more");

    let mut with_text = screen("b", &TWO_ROWS);
    with_text.set_text_content("Caption", "a caption");
    let run = assert_draws_as_a_tree_built_again(&[(screen("b", &TWO_ROWS), 0), (with_text, 16)]);
    assert_eq!(run.cache.trees_built, 2, "a text that is new");
}

#[test]
fn test_views_that_share_unique_ids_build_the_tree_again() {
    // Two instances swapped with one variant: its views are in the tree twice, with the same
    // unique ids.
    let both = |step: &str| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_override("Panel2", format!("step={step}"));
        customizations
    };
    let run =
        assert_draws_as_a_tree_built_again(&[(both("a"), 0), (both("b"), 16), (both("a"), 32)]);
    assert_eq!(run.cache.trees_built, 3);

    // The second instance is swapped later: the update that brings the shared ids into the
    // tree is taken in place, with a layout computed anew; the next change builds the tree.
    let run = assert_draws_as_a_tree_built_again(&[
        (screen("b", &TWO_ROWS), 0),
        (both("b"), 16),
        (both("b"), 32),
        (both("a"), 48),
    ]);
    assert_eq!(run.cache.trees_built, 2);
}

#[test]
fn test_unique_ids_of_list_items_start_over_before_they_run_out() {
    let start = Instant::now();
    let mut run = Run::new(start);
    run.frame(&screen("a", &TWO_ROWS), 0);
    run.cache.next_list_item_uid = u32::MAX / 2 + 1;
    run.frame(&screen("a", &[TWO_ROWS[0]]), 16);
    assert_eq!(run.cache.trees_built, 2, "the tree was built again");
    assert!(run.cache.next_list_item_uid < 200_000, "and its ids start over");
}

#[test]
fn test_a_subtree_swapped_while_hidden_starts_its_transition_where_it_was_laid_out() {
    let hidden = |step: &str, opacity: f32| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_opacity("Panel", opacity);
        customizations.set_animation_override("Panel", animated(100));
        customizations
    };
    // swapped while it is not drawn, then shown and swapped back in one frame
    let run = assert_draws_as_a_tree_built_again(&[
        (hidden("a", 1.0), 0),
        (hidden("a", 0.0), 16),
        (hidden("b", 0.0), 32),
        (hidden("a", 1.0), 48),
        (hidden("a", 1.0), 98),
        (hidden("a", 1.0), 160),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_list_built_again_while_hidden_starts_its_transition_where_it_was_laid_out() {
    let list = |rows: &[(&str, &str, &str)], opacity: f32| {
        let mut customizations = screen("a", rows);
        customizations.set_opacity("List", opacity);
        customizations.set_animation_override("List", animated(100));
        customizations
    };
    let three = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")];
    let run = assert_draws_as_a_tree_built_again(&[
        (list(&TWO_ROWS, 1.0), 0),
        (list(&TWO_ROWS, 0.0), 16),
        (list(&three, 0.0), 32),
        (list(&[TWO_ROWS[1]], 1.0), 48),
        (list(&[TWO_ROWS[1]], 1.0), 98),
        (list(&[TWO_ROWS[1]], 1.0), 160),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_an_update_in_one_subtree_while_another_one_animates() {
    let animated_panel = |step: &str, rows: &[(&str, &str, &str)]| {
        let mut customizations = screen(step, rows);
        customizations.set_animation_override("Panel", animated(100));
        customizations.set_animation_override("A", animated(100));
        customizations
    };
    let three = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")];
    let selected = [TWO_ROWS[0], ("2", "selected", "two"), ("3", "default", "three")];
    let run = assert_draws_as_a_tree_built_again(&[
        (animated_panel("a", &TWO_ROWS), 0),
        // the panel's transition runs while the list changes twice
        (animated_panel("b", &TWO_ROWS), 32),
        (animated_panel("b", &three), 60),
        (animated_panel("b", &selected), 82),
        // both change in one frame, in the middle of the transition
        (animated_panel("a", &[TWO_ROWS[0]]), 100),
        (animated_panel("a", &[TWO_ROWS[0]]), 150),
        (animated_panel("a", &[TWO_ROWS[0]]), 250),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_list_items_that_name_no_view() {
    let with_none = |rows: &[(&str, &str, &str)], none_at: usize| {
        let mut items = self::rows(rows).items().clone();
        let none = ListItem::new(
            "none".into(),
            "none".into(),
            NodeSelector::None,
            RenderCustomizations::new(),
        );
        items.insert(none_at.min(items.len()), none);
        let mut customizations = RenderCustomizations::new();
        customizations.set_override("Panel", "step=a");
        customizations.set_list_override("List", ListCustomization::new(items));
        customizations
    };
    let three = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")];
    let run = assert_draws_as_a_tree_built_again(&[
        (with_none(&TWO_ROWS, 1), 0),
        (with_none(&three, 1), 16),
        (with_none(&three, 0), 32),
        (with_none(&[TWO_ROWS[1]], 3), 48),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_list_items_with_one_id() {
    // which child was cloned for which item is not known: none is kept
    let run = assert_draws_as_a_tree_built_again(&[
        (screen("a", &[("1", "default", "one"), ("1", "default", "uno")]), 0),
        (screen("a", &[("1", "default", "one"), ("1", "default", "uno"), TWO_ROWS[1]]), 16),
        (screen("a", &[("1", "default", "uno")]), 32),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_lists_in_lists_animate_as_their_items_say() {
    // two levels: the middle lists animate, as the first group's item says
    let two_levels = |mid: &[&str]| {
        nested(mid, &["x"], |first| first.set_animation_override("Mid", animated(100)))
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (two_levels(&["m1", "m2"]), 0),
        (two_levels(&["m1", "m2", "m3"]), 16),
        (two_levels(&["m1", "m2", "m3"]), 66),
        (two_levels(&["m2"]), 132),
        (two_levels(&["m2"]), 250),
    ]);
    assert_eq!(run.cache.trees_built, 1);

    // three levels: the innermost lists, as the first group's item says two levels up
    let three_levels = |inner: &[&str]| {
        nested(&["m1", "m2"], inner, |first| first.set_animation_override("Inner", animated(100)))
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (three_levels(&["x", "y"]), 0),
        (three_levels(&["x", "y", "z"]), 16),
        (three_levels(&["x", "y", "z"]), 66),
        (three_levels(&["x", "y", "z"]), 132),
        (three_levels(&["y"]), 150),
        (three_levels(&["y"]), 250),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_spent_layout_is_computed_anew() {
    let start = Instant::now();
    let mut run = Run::new(start);
    run.frame(&screen("a", &TWO_ROWS), 0);
    Arc::get_mut(run.cache.cached_layout.as_mut().unwrap()).unwrap().spend();

    let (in_place, _) = run.frame(&screen("b", &TWO_ROWS), 16);
    assert_eq!(run.cache.trees_built, 1, "the tree is updated in place");
    assert!(!run.cache.cached_layout.as_ref().unwrap().is_spent(), "with a new layout");

    let mut again = Run::new(start);
    again.frame(&screen("a", &TWO_ROWS), 0);
    let mut forced = screen("b", &TWO_ROWS);
    forced.set_display("NoSuchNode", DisplayState::Gone);
    assert_eq!(in_place, again.frame(&forced, 16).0, "drawn as a tree built again");
}

/// Panel2 hidden, then shown with another variant and a transition. A kept tree that started
/// the transition from the view's last drawn state or place drew what a tree built again does
/// not.
fn hidden_panel2(
    step: &str,
    rows: &[(&str, &str, &str)],
    step2: Option<&str>,
    shown: bool,
) -> RenderCustomizations {
    let mut customizations = screen(step, rows);
    if let Some(step2) = step2 {
        customizations.set_override("Panel2", format!("step={step2}"));
    }
    customizations.set_opacity("Panel2", if shown { 1.0 } else { 0.0 });
    customizations.set_animation_override("Panel2", animated(100));
    customizations
}

#[test]
fn test_a_hidden_view_moved_by_an_update_starts_its_transition_where_it_was_laid_out() {
    // Panel grows while Panel2 is hidden: the layout moves Panel2 down; shown again, Panel2's
    // transition starts at its new place, as on a tree built again.
    let run = assert_draws_as_a_tree_built_again(&[
        (hidden_panel2("a", &TWO_ROWS, None, true), 0),
        (hidden_panel2("a", &TWO_ROWS, None, false), 16),
        (hidden_panel2("b", &TWO_ROWS, None, false), 32),
        (hidden_panel2("a", &TWO_ROWS, Some("b"), true), 48),
        (hidden_panel2("a", &TWO_ROWS, Some("b"), true), 98),
        (hidden_panel2("a", &TWO_ROWS, Some("b"), true), 200),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_view_hidden_during_an_unrelated_update_fades_in_as_a_new_view() {
    // The rows change while Panel2 is hidden; shown with another variant, it fades in from the
    // opacity of a new view, not from the opacity it was last drawn with.
    let three = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three")];
    let run = assert_draws_as_a_tree_built_again(&[
        (hidden_panel2("a", &TWO_ROWS, None, true), 0),
        (hidden_panel2("a", &TWO_ROWS, None, false), 16),
        (hidden_panel2("a", &three, None, false), 32),
        (hidden_panel2("a", &three, Some("b"), true), 48),
        (hidden_panel2("a", &three, Some("b"), true), 98),
        (hidden_panel2("a", &three, Some("b"), true), 200),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_change_that_finds_no_view_still_gives_hidden_views_a_new_view_s_state() {
    // The rows' Mark changes while the list is empty: the structure changed, no view of the
    // tree did. Panel2, hidden meanwhile, fades in later from a new view's opacity.
    let frame = |on: bool, step2: Option<&str>, shown: bool| {
        let mut customizations = hidden_panel2("a", &[], step2, shown);
        customizations.set_override("Mark", format!("on={on}"));
        customizations
    };
    let run = assert_draws_as_a_tree_built_again(&[
        (frame(false, None, true), 0),
        (frame(false, None, false), 16),
        (frame(true, None, false), 32),
        (frame(true, Some("b"), true), 48),
        (frame(true, Some("b"), true), 98),
        (frame(true, Some("b"), true), 200),
    ]);
    assert_eq!(run.cache.trees_built, 1);
}

#[test]
fn test_a_view_hidden_while_it_animates_shows_what_changed_meanwhile() {
    // A's transition runs when Panel is hidden, A's opacity changes while Panel is hidden, and
    // Panel is shown again after the transition's duration in a frame that changes nothing else.
    // A is drawn as a fresh run draws it: with its new opacity, not with the transition's end.
    let frame = |step: &str, panel: f32, a: Option<f32>| {
        let mut customizations = screen(step, &TWO_ROWS);
        customizations.set_animation_override("Panel", animated(100));
        customizations.set_animation_override("A", animated(100));
        customizations.set_opacity("Panel", panel);
        if let Some(a) = a {
            customizations.set_opacity("A", a);
        }
        customizations
    };
    let start = Instant::now();
    let mut run = Run::new(start);
    run.frame(&frame("a", 1.0, None), 0);
    run.frame(&frame("b", 1.0, None), 16); // the transition starts
    run.frame(&frame("b", 0.0, None), 34); // Panel is hidden 18 ms into it
    run.frame(&frame("b", 0.0, Some(0.5)), 50); // A changes while Panel is hidden
    let (shown, shown_next) = run.frame(&frame("b", 1.0, Some(0.5)), 300);

    let mut fresh = Run::new(start);
    let (expected, expected_next) = fresh.frame(&frame("b", 1.0, Some(0.5)), 300);
    let difference = shown.iter().zip(&expected).position(|(a, b)| a != b);
    assert!(
        difference.is_none() && shown.len() == expected.len(),
        "the first difference at {difference:?}:\n shown:      {}\n fresh run: {}",
        difference.map(|at| shown[at].as_str()).unwrap_or("-"),
        difference.map(|at| expected[at].as_str()).unwrap_or("-"),
    );
    assert!(shown_next == expected_next, "the next frame asked for differs from a fresh run's");
}

#[test]
fn test_a_frame_updates_the_hashes_of_the_frame_before() {
    let frame = |step: &str, rows: &[(&str, &str, &str)], header: f32, footer: f32| {
        let mut customizations = screen(step, rows);
        customizations.set_opacity("Header", header);
        customizations.set_opacity("Footer", footer);
        customizations
    };
    let mut run = Run::new(Instant::now());

    let first = frame("a", &TWO_ROWS, 1.0, 1.0);
    run.frame(&first, 0);
    assert_eq!(run.cache.hashes_followed, 0, "the first frame hashes every node");
    assert_eq!(run.cache.last_hashes, Some(customization_hashes(&first)));

    // one opacity of four nodes changed: the hashes of the frame before are updated
    let faded = frame("a", &TWO_ROWS, 0.5, 1.0);
    run.frame(&faded, 16);
    assert_eq!(run.cache.hashes_followed, 1);
    assert_eq!(run.cache.last_hashes, Some(customization_hashes(&faded)));

    // nothing changed
    run.frame(&faded, 32);
    assert_eq!(run.cache.hashes_followed, 2);

    // every node changed, the list with more rows: hashing the frame in full costs less
    let four_rows = [TWO_ROWS[0], TWO_ROWS[1], ("3", "default", "three"), ("4", "default", "four")];
    let other = frame("b", &four_rows, 0.3, 0.9);
    run.frame(&other, 48);
    assert_eq!(run.cache.hashes_followed, 2);
    assert_eq!(run.cache.last_hashes, Some(customization_hashes(&other)));
}
