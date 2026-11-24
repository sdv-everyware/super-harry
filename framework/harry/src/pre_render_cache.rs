use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::Arc;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_renderer::layout::DynamicLayout;
use customizations::render_customizations::RenderCustomizations;
use customizations::Customized;
use squoosh::view::SquooshView;

/// A cache that persists state between frames to optimize the rendering pipeline.
///
/// # Purpose
/// The `PreRenderCache` is designed to eliminate redundant work in the "Overrides" and "Resolve
/// Variables" passes of the rendering pipeline.
///
/// # Mechanism
/// - **Change Detection:** The cache stores hashes/values for `RenderCustomizations`,
///   `DesignTokensAndVariables`, and `LocalVariableCollection`. Before generating a new display
///   list, the renderer compares the current frame's inputs against these cached values.
/// - **Tree Reuse:** If all inputs match, `tree` is reused as it is: the view hierarchy
///   *after* structural overrides and variable resolution, with the drawn state of the last
///   frame. A frame writes only that state (layout bounds, drawn styles, animations), never
///   the resolved design, so no frame copies the tree. This skips the tree traversal, the
///   copy and the variable lookups.
/// - **Tree Update:** If only the structural customizations of some nodes differ (another
///   variant, other list items), the subtrees of those nodes are built again in `tree` and
///   the layout follows them; the rest of the tree and of the layout is kept. Any other
///   difference builds a new tree.
/// - **Animation State:** When a frame builds a new tree, the running animations of the old
///   one move over (the old tree is the previous frame's state for that one frame). A
///   subtree built again in place takes them from the subtree it replaces.
#[derive(Clone, Default)]
pub struct PreRenderCache {
    /// A hash of the `RenderCustomizations` that affect the structure or layout of the view tree.
    /// This includes: `Variant`, `ListCustomization`, which nodes have a `TextContent`,
    /// `ImageContent`, `NodeSizeOverride`, and a `DisplayState::Gone`.
    pub last_structural_layout_hash: u64,

    /// A hash of the text contents (`TextContent`, also in list items). A text change keeps the
    /// resolved tree: the texts are set in it and only their nodes are laid out again
    /// (`DynamicLayout::relayout_texts`). Updated when the cached tree carries the texts.
    pub last_content_hash: u64,

    /// A hash of the `RenderCustomizations` that only affect the visual display.
    /// This includes: `Visibility`, `Opacity`, `MeterValue`, `BackgroundClear`,
    /// `Interactive`, `AnimationOverride`, `NodePositionOverride` and `ExternalImage`.
    pub last_display_hash: u64,

    /// The design tokens and variables used in the last frame.
    pub last_tokens: DesignTokensAndVariables,

    /// A hash of the `LocalVariableCollection` used in the last frame.
    pub last_local_variable_collection_hash: u64,

    /// The output of the "Resolve Variables" Pass from the previous frame.
    /// The `SquooshView` tree: structural overrides applied and variables resolved, plus the
    /// drawn state of the last frame (layout bounds, drawn styles, running animations). The
    /// next frame takes it, works on it and puts it back; it is copied by nobody. A frame
    /// whose structural inputs changed builds a new tree and takes the running animations
    /// from this one.
    pub tree: Option<SquooshView>,

    /// The computed layout from the previous frame.
    /// Reused if the resolved tree and root size match the current frame.
    pub cached_layout: Option<Arc<DynamicLayout>>,

    /// The width of the root node used for the last layout computation.
    pub last_root_width: f32,

    /// The height of the root node used for the last layout computation.
    pub last_root_height: f32,

    /// The ID of the root node requested in the last frame.
    pub last_root_node_id: String,

    /// The customizations of the last frame: a frame whose structural customizations differ
    /// from them in a few nodes updates the tree in place (`structural_changes`), and with
    /// the pass timing on (`HAR_PASS_TIMING=1`) the log says what made a frame build the
    /// tree again.
    pub last_customizations: Option<Arc<RenderCustomizations>>,

    /// The hashes of `last_customizations`, written together with it. The next frame updates
    /// them for the nodes whose customizations changed (`followed_hashes`); without them it
    /// hashes every node.
    pub(crate) last_hashes: Option<CustomizationHashes>,

    /// The next `unique_id` for a view cloned for a list item. A tree built again starts
    /// them over, a tree updated in place goes on from here.
    pub(crate) next_list_item_uid: u32,

    /// For tests: how many trees were built for this cache. A frame that reuses the tree or
    /// updates it in place leaves the number as it is.
    #[cfg(test)]
    pub(crate) trees_built: u32,

    /// For tests: how many frames updated the hashes of the frame before (`followed_hashes`)
    /// instead of hashing every node.
    #[cfg(test)]
    pub(crate) hashes_followed: u32,
}

/// The hashes of a set of customizations, see `customization_hashes`.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CustomizationHashes {
    /// Customizations that change the tree or the layout: the resolved tree is rebuilt.
    pub structural: u64,
    /// Customizations that only change the drawing: a new display list.
    pub display: u64,
    /// The text contents: set in the resolved tree in place and laid out again there.
    pub content: u64,
}

/// Calculates stable hashes for `RenderCustomizations`.
///
/// Returns a tuple containing:
/// 1. `structural_layout_hash`: Hash of customizations that affect structure or layout.
/// 2. `display_hash`: Hash of customizations that only affect visual display.
///
/// The text contents are in neither (`customization_hashes().content`).
pub fn compute_customization_hashes(customizations: &RenderCustomizations) -> (u64, u64) {
    let hashes = customization_hashes(customizations);
    (hashes.structural, hashes.display)
}

impl CustomizationHashes {
    /// Adds the part of one node (`node_hashes`) to each of the three hashes.
    fn add(&mut self, node: CustomizationHashes) {
        self.structural = self.structural.wrapping_add(node.structural);
        self.display = self.display.wrapping_add(node.display);
        self.content = self.content.wrapping_add(node.content);
    }

    /// Subtracts the part of one node that was added before.
    fn remove(&mut self, node: CustomizationHashes) {
        self.structural = self.structural.wrapping_sub(node.structural);
        self.display = self.display.wrapping_sub(node.display);
        self.content = self.content.wrapping_sub(node.content);
    }
}

/// The structural, display and content hashes of the customizations (`CustomizationHashes`).
///
/// Each of the three is the sum of the parts of the single nodes (`node_hashes`). Equal
/// customizations give equal hashes in whatever order their nodes come, and the hashes of a
/// frame can be updated from those of the frame before (`followed_hashes`).
///
/// Customizations that are equal with `==` have equal hashes: 0.0 and -0.0 are hashed alike.
/// The one exception is in the display hash: an animation override is hashed by its debug
/// text, in which the two zeros differ.
pub fn customization_hashes(customizations: &RenderCustomizations) -> CustomizationHashes {
    let mut hashes = CustomizationHashes::default();
    for (key, collection) in customizations.iter() {
        hashes.add(node_hashes(key, collection));
    }
    hashes
}

/// Returns the hashes of the customizations `now`, updated from `last`, the hashes of the
/// customizations `before`: for every node in `changed`, the nodes that `now` and `before`
/// customize differently (`RenderCustomizations::changed_since`), the part it had is
/// subtracted and the part it has is added. The result is what `customization_hashes(now)`
/// returns, for the cost of the changed nodes instead of every node of the frame.
///
/// The exception named at `customization_hashes` applies: a node whose animation override
/// holds a 0.0 that became -0.0 is not among the changed nodes and keeps its part of the
/// display hash.
pub(crate) fn followed_hashes(
    last: CustomizationHashes,
    before: &RenderCustomizations,
    now: &RenderCustomizations,
    changed: &[&str],
) -> CustomizationHashes {
    let mut hashes = last;
    for name in changed {
        if let Some(was) = before.get(name) {
            hashes.remove(node_hashes(name, was));
        }
        if let Some(is) = now.get(name) {
            hashes.add(node_hashes(name, is));
        }
    }
    hashes
}

/// Whether updating the hashes for the nodes `changed` costs less than hashing every node of
/// `now` (`followed_hashes` against `customization_hashes`). A changed node is hashed twice,
/// as it was and as it is, and a list costs as much as it has items: a frame that changes
/// the one long list of a few nodes is cheaper to hash in full.
pub(crate) fn following_is_cheaper(
    before: &RenderCustomizations,
    now: &RenderCustomizations,
    changed: &[&str],
) -> bool {
    fn cost(collection: Option<&impl Customized>) -> usize {
        collection.map_or(0, |c| 1 + c.get_list_customization().map_or(0, |list| list.len()))
    }
    let following: usize =
        changed.iter().map(|name| cost(before.get(name)) + cost(now.get(name))).sum();
    let in_full: usize = now.iter().map(|(_, collection)| cost(Some(collection))).sum();
    following <= in_full
}

/// Returns the bits of `value` for a hash, the same for 0.0 and -0.0: the two are equal
/// with `==`, which is how the customizations of two frames are compared.
pub(crate) fn bits(value: f32) -> u32 {
    if value == 0.0 {
        0.0f32.to_bits()
    } else {
        value.to_bits()
    }
}

/// What the customizations `collection` of the node `key` give to each of the three hashes:
/// the node's name with a hash of the customizations of that kind, and 0 where it has none.
fn node_hashes(key: &str, collection: &impl Customized) -> CustomizationHashes {
    // --- Structural Layout Hashing ---
    let mut node_structural_hasher = DefaultHasher::new();
    let mut has_structural_layout = false;
    // --- Content Hashing ---
    let mut node_content_hasher = DefaultHasher::new();
    let mut has_content = false;

    if let Some(v) = collection.get_override() {
        v.hash(&mut node_structural_hasher);
        has_structural_layout = true;
    }
    // List items: which nodes get cloned, in which order, and each item's structural
    // customizations (e.g. text) are structural. Their display customizations (opacity,
    // position) and the content descriptor only need a new display list, so a list whose
    // rows fade or slide does not rebuild the resolved tree every frame.
    let mut list_display = None;
    if let Some(v) = collection.get_list_customization() {
        let mut items_display_hasher = DefaultHasher::new();
        for item in v.items() {
            item.unique_id().hash(&mut node_structural_hasher);
            format!("{:?}", item.node_selector()).hash(&mut node_structural_hasher);
            let item_hashes = customization_hashes(item.render_customization());
            item_hashes.structural.hash(&mut node_structural_hasher);
            item.content_descriptor().hash(&mut items_display_hasher);
            item_hashes.display.hash(&mut items_display_hasher);
            item.unique_id().hash(&mut node_content_hasher);
            item_hashes.content.hash(&mut node_content_hasher);
            has_content = true;
        }
        list_display = Some(items_display_hasher.finish());
        has_structural_layout = true;
    }
    // A text: that the node has one is structural (the override pass sets it in the tree),
    // what it says is content (set in place, laid out again).
    if let Some(v) = collection.get_text() {
        "text".hash(&mut node_structural_hasher);
        has_structural_layout = true;
        v.hash(&mut node_content_hasher);
        has_content = true;
    }
    if let Some(v) = collection.get_image_content() {
        format!("{:?}", v).hash(&mut node_structural_hasher);
        has_structural_layout = true;
    }
    if let Some(v) = collection.get_node_size_override() {
        v.width().map(bits).hash(&mut node_structural_hasher);
        v.height().map(bits).hash(&mut node_structural_hasher);
        has_structural_layout = true;
    }

    if let Some(v) = collection.get_display() {
        if v == customizations::render_customizations::DisplayState::Gone {
            "Gone".hash(&mut node_structural_hasher);
            has_structural_layout = true;
        }
    }

    // --- Display Hashing ---
    let mut node_display_hasher = DefaultHasher::new();
    let mut has_display = false;

    if let Some(v) = collection.get_visibility() {
        v.hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = collection.get_opacity() {
        bits(v).hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = collection.get_meter_value() {
        bits(v).hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = collection.get_background_clear() {
        v.hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = collection.is_interactive() {
        v.hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = collection.get_animation_customization() {
        format!("{:?}", v).hash(&mut node_display_hasher);
        has_display = true;
    }
    // Display, not structural: the position override is only applied as a translation
    // when the display list is generated (generation.rs); the layout never reads it.
    // Hashed as structural it made every frame of a moving panel rebuild the resolved
    // tree and rerun the whole layout.
    if let Some(v) = collection.get_node_position_override() {
        v.x().map(bits).hash(&mut node_display_hasher);
        v.y().map(bits).hash(&mut node_display_hasher);
        has_display = true;
    }
    if let Some(v) = list_display {
        v.hash(&mut node_display_hasher);
        has_display = true;
    }
    // Display, not structural: only the display list reads an external image (an entry
    // with its tag, generation.rs); the resolved tree and the layout never do. Hashed as
    // structural, a zone that came or went built the whole tree again, also in the middle
    // of an animation.
    if let Some(v) = collection.get_external_image_content() {
        v.tag.hash(&mut node_display_hasher);
        has_display = true;
    }

    // A node's part holds its name: the same customizations on another node are another
    // part. The parts are summed, so a node without customizations of a kind gives 0.
    let part = |has: bool, node_hasher: DefaultHasher| {
        if !has {
            return 0;
        }
        let mut hasher = DefaultHasher::new();
        key.hash(&mut hasher);
        node_hasher.finish().hash(&mut hasher);
        hasher.finish()
    };
    CustomizationHashes {
        structural: part(has_structural_layout, node_structural_hasher),
        display: part(has_display, node_display_hasher),
        content: part(has_content, node_content_hasher),
    }
}

/// How the structural customizations of a node changed between two frames, when the resolved
/// tree can take the change in place (`structural_changes`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StructuralChange {
    /// The node is swapped with another variant; its list items follow the swap.
    Variant,
    /// The node has other list items.
    List,
}

/// Whether two list items make the same views: the same item, cloned from the same node, with
/// the same structural customizations (as `customization_hashes` hashes a list item).
pub(crate) fn same_list_item(
    before: &customizations::render_customizations::ListItem,
    now: &customizations::render_customizations::ListItem,
) -> bool {
    before.unique_id() == now.unique_id()
        && before.node_selector() == now.node_selector()
        && customization_hashes(before.render_customization()).structural
            == customization_hashes(now.render_customization()).structural
}

/// The structural customizations of a node that the resolved tree cannot take in place: that
/// it has a text, its image, its size, that it is gone. As `customization_hashes` hashes them.
fn fixed_structure(
    collection: &impl Customized,
) -> (bool, String, Option<(Option<u32>, Option<u32>)>, bool) {
    let describe = |value: Option<String>| value.unwrap_or_default();
    (
        collection.get_text().is_some(),
        describe(collection.get_image_content().map(|v| format!("{:?}", v))),
        collection.get_node_size_override().map(|v| (v.width().map(bits), v.height().map(bits))),
        collection.get_display() == Some(customizations::render_customizations::DisplayState::Gone),
    )
}

/// The nodes whose structural customizations differ between two frames, by name, when the
/// resolved tree of the frame `before` can take every difference in place: a node is swapped
/// with another variant, a node has other list items.
///
/// None when a difference is of another kind (a text, an image or a size that is new, gone or
/// another one, a node that is gone or back, a variant or a list that a node has no more):
/// the tree is built again. What counts as structural is what `customization_hashes` puts
/// into the structural hash; the two are kept in step.
pub(crate) fn structural_changes<'a>(
    before: &RenderCustomizations,
    now: &'a RenderCustomizations,
) -> Option<HashMap<&'a str, StructuralChange>> {
    let mut changes = HashMap::new();
    for (key, is) in now.iter() {
        let was = before.get(key);
        if fixed_structure(&was) != fixed_structure(is) {
            return None;
        }
        let variant_changed = match (was.get_override(), is.get_override()) {
            (was, is) if was == is => false,
            // The design's own views come back with a tree built again only.
            (Some(_), None) => return None,
            _ => true,
        };
        let list_changed = match (was.get_list_customization(), is.get_list_customization()) {
            (None, None) => false,
            (Some(was), Some(is)) => {
                was.len() != is.len()
                    || !was.items().iter().zip(is.items()).all(|(was, is)| same_list_item(was, is))
            }
            (Some(_), None) => return None,
            (None, Some(_)) => true,
        };
        if variant_changed {
            changes.insert(key.as_str(), StructuralChange::Variant);
        } else if list_changed {
            changes.insert(key.as_str(), StructuralChange::List);
        }
    }
    // A node the frame before customized and this one does not.
    for (key, was) in before.iter() {
        if now.get(key).is_some() {
            continue;
        }
        if was.get_override().is_some()
            || was.get_list_customization().is_some()
            || fixed_structure(was) != Default::default()
        {
            return None;
        }
    }
    Some(changes)
}

/// Calculates a hash for the `LocalVariableCollection`.
pub fn hash_local_variable_collection(collection: &Option<LocalVariableCollection>) -> u64 {
    let mut hasher = DefaultHasher::new();
    collection.hash(&mut hasher);
    hasher.finish()
}

#[cfg(test)]
mod tests {
    use super::*;
    use customizations::render_customizations::{
        DisplayState, ListCustomization, NodePositionOverride, NodeSizeOverride,
        RenderCustomizations,
    };

    #[test]
    fn test_hashes_followed_from_the_last_frame_are_the_hashes_of_the_frame() {
        use customizations::render_customizations::{ListItem, NodeSelector};
        let list = |ids: &[&str], opacity: f32, label: &str| {
            ListCustomization::new(
                ids.iter()
                    .map(|id| {
                        let mut item = RenderCustomizations::new();
                        item.set_opacity("dot", opacity);
                        item.set_text_content("label", label);
                        ListItem::new(
                            id.to_string(),
                            label.to_string(),
                            NodeSelector::simple_node("row"),
                            item,
                        )
                    })
                    .collect(),
            )
        };
        let kept = list(&["a", "b"], 1.0, "kept");
        // frames that differ in every kind of customization, in the nodes they customize and
        // in a list that is shared, made anew, or changed
        let frames: Vec<RenderCustomizations> = vec![
            RenderCustomizations::new(),
            {
                let mut c = RenderCustomizations::new();
                c.set_text_content("title", "one");
                c.set_opacity("bar", 1.0);
                c.set_list_override("list", kept.clone());
                c
            },
            {
                let mut c = RenderCustomizations::new();
                c.set_text_content("title", "one");
                c.set_opacity("bar", 0.5);
                c.set_list_override("list", kept.clone());
                c
            },
            {
                let mut c = RenderCustomizations::new();
                c.set_text_content("title", "two");
                c.set_opacity("bar", 0.5);
                c.set_override("bar", "state=on");
                c.set_list_override("list", list(&["a", "b"], 1.0, "kept"));
                c.set_visibility("badge", false);
                c
            },
            {
                let mut c = RenderCustomizations::new();
                c.set_override("bar", "state=off");
                c.set_meter_value("needle", 30.0);
                c.set_interactive("needle", true);
                c.set_list_override("list", list(&["b", "a", "c"], 0.5, "other"));
                c.set_display("badge", DisplayState::Gone);
                c.set_node_position_override("card", NodePositionOverride::new(Some(4.0), None));
                c.set_node_size_override("card", NodeSizeOverride::new(Some(10.0), Some(20.0)));
                c
            },
            {
                let mut c = RenderCustomizations::new();
                c.set_text_content("needle", "a text on another node");
                c.set_list_override("list", list(&[], 1.0, "kept"));
                c.set_list_override("other list", kept.clone());
                c
            },
        ];
        for before in &frames {
            for now in &frames {
                let changed = now.changed_since(before);
                assert_eq!(
                    followed_hashes(customization_hashes(before), before, now, &changed),
                    customization_hashes(now),
                    "from {before:?} to {now:?}"
                );
            }
        }
        // one of the three stays where its kind of customization did not change
        let (plain, faded) = (customization_hashes(&frames[1]), customization_hashes(&frames[2]));
        assert_eq!((plain.structural, plain.content), (faded.structural, faded.content));
        assert_ne!(plain.display, faded.display);
        // and the content hash tells two texts apart
        assert_ne!(customization_hashes(&frames[3]).content, faded.content);
    }

    #[test]
    fn test_a_zero_of_either_sign_has_one_hash() {
        // 0.0 and -0.0 are equal, so a node that goes from one to the other is not among the
        // changed nodes: its part of the hashes must be the same, or the next change of the
        // node would subtract a part that was never added.
        let frame = |value: f32| {
            let mut c = RenderCustomizations::new();
            c.set_opacity("bar", value);
            c.set_meter_value("needle", value);
            c.set_node_position_override("card", NodePositionOverride::new(Some(value), None));
            c.set_node_size_override("card", NodeSizeOverride::new(Some(value), Some(value)));
            c
        };
        assert_eq!(customization_hashes(&frame(0.0)), customization_hashes(&frame(-0.0)));
        assert_ne!(customization_hashes(&frame(0.0)), customization_hashes(&frame(5.0)));

        let frames = [frame(0.0), frame(-0.0), frame(5.0), frame(-0.0), frame(0.0)];
        let mut hashes = customization_hashes(&frames[0]);
        for pair in frames.windows(2) {
            let (before, now) = (&pair[0], &pair[1]);
            hashes = followed_hashes(hashes, before, now, &now.changed_since(before));
            assert_eq!(hashes, customization_hashes(now));
        }
    }

    #[test]
    fn test_following_is_weighed_by_the_items_of_the_changed_lists() {
        use customizations::render_customizations::{ListItem, NodeSelector};
        let list = |rows: usize, opacity: f32| {
            ListCustomization::new(
                (0..rows)
                    .map(|row| {
                        let mut item = RenderCustomizations::new();
                        item.set_opacity("dot", opacity);
                        ListItem::new(
                            row.to_string(),
                            row.to_string(),
                            NodeSelector::simple_node("row"),
                            item,
                        )
                    })
                    .collect(),
            )
        };
        let frame = |rows: usize, row_opacity: f32, bar: f32| {
            let mut c = RenderCustomizations::new();
            for node in ["a", "b", "c", "d"] {
                c.set_visibility(node, true);
            }
            c.set_opacity("bar", bar);
            c.set_list_override("list", list(rows, row_opacity));
            c
        };
        let follows = |before: &RenderCustomizations, now: &RenderCustomizations| {
            following_is_cheaper(before, now, &now.changed_since(before))
        };
        // one plain node of six changed
        assert!(follows(&frame(20, 1.0, 1.0), &frame(20, 1.0, 0.5)));
        // the long list changed: hashing it as it was and as it is costs more than the frame
        assert!(!follows(&frame(20, 1.0, 1.0), &frame(20, 0.5, 1.0)));
        // a short list among many nodes
        assert!(follows(&frame(1, 1.0, 1.0), &frame(1, 0.5, 1.0)));
        // nothing changed
        assert!(follows(&frame(20, 1.0, 1.0), &frame(20, 1.0, 1.0)));
    }

    #[test]
    fn test_hash_stability() {
        let mut c1 = RenderCustomizations::new();
        c1.set_text_content("node1", "text");
        c1.set_visibility("node2", true);

        let mut c2 = RenderCustomizations::new();
        // Insert in different order
        c2.set_visibility("node2", true);
        c2.set_text_content("node1", "text");

        assert_eq!(
            compute_customization_hashes(&c1),
            compute_customization_hashes(&c2),
            "Hashes should be stable regardless of insertion order"
        );
    }

    #[test]
    fn test_structural_change_affects_structural_hash() {
        let mut c1 = RenderCustomizations::new();
        c1.set_text_content("node1", "text1");

        let mut c2 = RenderCustomizations::new();
        c2.set_text_content("node1", "text2");

        let h1 = customization_hashes(&c1);
        let h2 = customization_hashes(&c2);

        assert_eq!(h1.structural, h2.structural, "a text change keeps the resolved tree");
        assert_ne!(h1.content, h2.content, "the content hash tells the texts apart");
        assert_eq!(h1.display, h2.display, "Display hash should remain same for text changes");
        let mut c3 = RenderCustomizations::new();
        c3.set_text_content("node2", "text1");
        assert_ne!(
            customization_hashes(&c3).structural,
            h1.structural,
            "another node with a text: structural"
        );
    }

    #[test]
    fn test_compute_customization_hashes_visibility_opacity_structural() {
        // Base state: visible
        let mut cust1 = RenderCustomizations::new();
        cust1.set_display("Node", DisplayState::Visible);
        let (structural1, _) = compute_customization_hashes(&cust1);

        // Change to Invisible (not gone)
        let mut cust2 = RenderCustomizations::new();
        cust2.set_display("Node", DisplayState::Invisible);
        let (structural2, _) = compute_customization_hashes(&cust2);

        assert_eq!(
            structural1, structural2,
            "Structural hash should NOT change for transition between Visible and Invisible"
        );

        // Change to "gone" state
        let mut cust3 = RenderCustomizations::new();
        cust3.set_display("Node", DisplayState::Gone);
        let (structural3, _) = compute_customization_hashes(&cust3);

        assert_ne!(
            structural1, structural3,
            "Structural hash MUST change when entering 'gone' state"
        );

        // Change from "gone" to "invisible but not gone"
        let mut cust4 = RenderCustomizations::new();
        cust4.set_display("Node", DisplayState::Invisible);
        let (structural4, _) = compute_customization_hashes(&cust4);

        assert_ne!(
            structural3, structural4,
            "Structural hash MUST change when leaving 'gone' state"
        );

        assert_eq!(
            structural1, structural4,
            "Structural hash should match base state when not gone"
        );
    }

    #[test]
    fn test_display_change_affects_display_hash_only() {
        let mut c1 = RenderCustomizations::new();
        c1.set_visibility("node1", true);

        let mut c2 = RenderCustomizations::new();
        c2.set_visibility("node1", false);

        let (struct1, disp1) = compute_customization_hashes(&c1);
        let (struct2, disp2) = compute_customization_hashes(&c2);

        assert_eq!(struct1, struct2, "Structural hash should NOT change when visibility changes");
        assert_ne!(disp1, disp2, "Display hash should change when visibility changes");
    }

    #[test]
    fn test_mixed_changes() {
        let mut c1 = RenderCustomizations::new();
        c1.set_text_content("node1", "text");
        c1.set_opacity("node1", 0.5);

        let mut c2 = RenderCustomizations::new();
        c2.set_text_content("node1", "text"); // Same structural
        c2.set_opacity("node1", 1.0); // Different display

        let (struct1, disp1) = compute_customization_hashes(&c1);
        let (struct2, disp2) = compute_customization_hashes(&c2);

        assert_eq!(struct1, struct2);
        assert_ne!(disp1, disp2);

        let mut c3 = RenderCustomizations::new();
        c3.set_text_content("node1", "new_text"); // Different content, same structure
        c3.set_opacity("node1", 0.5); // Same display as c1

        let h1 = customization_hashes(&c1);
        let h3 = customization_hashes(&c3);
        assert_eq!(h1.structural, h3.structural);
        assert_ne!(h1.content, h3.content);
        assert_eq!(h1.display, h3.display);
    }

    #[test]
    fn test_all_structural_types() {
        let c = RenderCustomizations::new();
        let (base_struct, _) = compute_customization_hashes(&c);

        let mut c_variant = RenderCustomizations::new();
        c_variant.set_override("n", "v");
        assert_ne!(compute_customization_hashes(&c_variant).0, base_struct);

        let mut c_list = RenderCustomizations::new();
        c_list.set_list_override("n", ListCustomization::new(vec![]));
        assert_ne!(compute_customization_hashes(&c_list).0, base_struct);

        let mut c_img = RenderCustomizations::new();
        use customizations::ImageContentData;
        use har_types::resources::ResourceToken;
        c_img.set_image(
            "n",
            ImageContentData { width: 10, height: 10, id: ResourceToken::new(1, 1) },
        );
        assert_ne!(compute_customization_hashes(&c_img).0, base_struct);

        // only the display list reads an external image (test_all_display_types)
        let mut c_ext_img = RenderCustomizations::new();
        use customizations::ExternalImageContent;
        c_ext_img.set_external_image("n", ExternalImageContent { tag: "t".into() });
        assert_eq!(compute_customization_hashes(&c_ext_img).0, base_struct);

        let mut c_size = RenderCustomizations::new();
        c_size.set_node_size_override("n", NodeSizeOverride::new(Some(1.0), Some(1.0)));
        assert_ne!(compute_customization_hashes(&c_size).0, base_struct);
    }

    #[test]
    fn test_all_display_types() {
        let c = RenderCustomizations::new();
        let (_, base_disp) = compute_customization_hashes(&c);

        let mut c_vis = RenderCustomizations::new();
        c_vis.set_visibility("n", false);
        assert_ne!(compute_customization_hashes(&c_vis).1, base_disp);

        let mut c_ext_img = RenderCustomizations::new();
        c_ext_img.set_external_image("n", customizations::ExternalImageContent { tag: "t".into() });
        assert_ne!(compute_customization_hashes(&c_ext_img).1, base_disp);
        let mut c_other_tag = RenderCustomizations::new();
        c_other_tag
            .set_external_image("n", customizations::ExternalImageContent { tag: "u".into() });
        assert_ne!(
            compute_customization_hashes(&c_other_tag).1,
            compute_customization_hashes(&c_ext_img).1
        );

        let mut c_op = RenderCustomizations::new();
        c_op.set_opacity("n", 0.5);
        assert_ne!(compute_customization_hashes(&c_op).1, base_disp);

        let mut c_meter = RenderCustomizations::new();
        c_meter.set_meter_value("n", 0.5);
        assert_ne!(compute_customization_hashes(&c_meter).1, base_disp);

        let mut c_bg = RenderCustomizations::new();
        c_bg.set_background_clear("n", true);
        assert_ne!(compute_customization_hashes(&c_bg).1, base_disp);

        let mut c_int = RenderCustomizations::new();
        c_int.set_interactive("n", true);
        assert_ne!(compute_customization_hashes(&c_int).1, base_disp);

        let mut c_anim = RenderCustomizations::new();
        use customizations::AnimationOverride;
        c_anim.set_animation_override("n", AnimationOverride::DisableAnimation);
        assert_ne!(compute_customization_hashes(&c_anim).1, base_disp);

        let mut c_pos = RenderCustomizations::new();
        c_pos.set_node_position_override("n", NodePositionOverride::new(Some(1.0), Some(1.0)));
        assert_ne!(compute_customization_hashes(&c_pos).1, base_disp);
    }

    #[test]
    fn test_list_item_fade_keeps_structural_hash() {
        use customizations::render_customizations::{ListItem, NodeSelector};
        let list = |alpha: f32, text: &str| {
            let mut item = RenderCustomizations::new();
            item.set_text_content("label", text);
            item.set_opacity("row", alpha);
            let mut c = RenderCustomizations::new();
            c.set_list_override(
                "items",
                ListCustomization::new(vec![ListItem::new(
                    "0".to_string(),
                    format!("0|{alpha}"),
                    NodeSelector::Node { node_id: "row".to_string() },
                    item,
                )]),
            );
            customization_hashes(&c)
        };
        let a = list(0.5, "Wi-Fi");
        let b = list(0.6, "Wi-Fi");
        let c = list(0.6, "Bluetooth");
        assert_eq!(a.structural, b.structural, "fading a row is not structural");
        assert_ne!(a.display, b.display, "but it needs a new display list");
        assert_eq!(b.structural, c.structural, "a new row text keeps the tree");
        assert_ne!(b.content, c.content, "a new row text is content (laid out again in place)");
    }

    #[test]
    fn test_position_override_keeps_structural_hash() {
        // A moving panel must not invalidate the resolved tree and the layout.
        let mut a = RenderCustomizations::new();
        a.set_node_position_override("panel", NodePositionOverride::new(None, Some(10.0)));
        let mut b = RenderCustomizations::new();
        b.set_node_position_override("panel", NodePositionOverride::new(None, Some(11.0)));
        let (struct_a, disp_a) = compute_customization_hashes(&a);
        let (struct_b, disp_b) = compute_customization_hashes(&b);
        assert_eq!(struct_a, struct_b);
        assert_ne!(disp_a, disp_b);
    }
    /// A list of rows cloned from the component `Row`: (item id, variant).
    fn rows_of(rows: &[(&str, &str)]) -> ListCustomization {
        use customizations::render_customizations::{ListItem, NodeSelector};
        ListCustomization::new(
            rows.iter()
                .map(|(id, variant)| {
                    ListItem::new(
                        id.to_string(),
                        id.to_string(),
                        NodeSelector::component_variant("Row", *variant),
                        RenderCustomizations::new(),
                    )
                })
                .collect(),
        )
    }

    /// The changes between two frames, and that they are in step with the structural hash:
    /// the hashes differ exactly when there is a change or the tree must be built again.
    fn changes(
        before: &RenderCustomizations,
        now: &RenderCustomizations,
    ) -> Option<Vec<(String, StructuralChange)>> {
        let found = structural_changes(before, now);
        let same_hash =
            customization_hashes(before).structural == customization_hashes(now).structural;
        assert_eq!(
            same_hash,
            found.as_ref().is_some_and(|changes| changes.is_empty()),
            "the structural hash and structural_changes disagree"
        );
        found.map(|changes| {
            let mut changes: Vec<_> =
                changes.into_iter().map(|(name, change)| (name.to_string(), change)).collect();
            changes.sort_by(|a, b| a.0.cmp(&b.0));
            changes
        })
    }

    #[test]
    fn test_structural_changes_names_the_nodes_with_another_variant_or_list() {
        let mut before = RenderCustomizations::new();
        before.set_override("panel", "step=a");
        before.set_list_override("list", rows_of(&[("1", "state=default")]));
        before.set_text_content("title", "a title");
        before.set_opacity("panel", 1.0);
        assert_eq!(changes(&before, &before.clone()), Some(vec![]));

        // what does not change the structure
        let mut now = before.clone();
        now.set_text_content("title", "another title");
        now.set_opacity("panel", 0.5);
        now.set_visibility("list", false);
        assert_eq!(changes(&before, &now), Some(vec![]));

        let mut now = before.clone();
        now.set_override("panel", "step=b");
        assert_eq!(
            changes(&before, &now),
            Some(vec![("panel".to_string(), StructuralChange::Variant)])
        );

        // another item, another variant of an item, another order
        for rows in [
            vec![("1", "state=default"), ("2", "state=default")],
            vec![("1", "state=selected")],
            vec![("2", "state=default")],
            vec![],
        ] {
            let mut now = before.clone();
            now.set_list_override("list", rows_of(&rows));
            assert_eq!(
                changes(&before, &now),
                Some(vec![("list".to_string(), StructuralChange::List)]),
                "{rows:?}"
            );
        }

        // a variant and a list that are new, one node with both: its list follows the swap
        let mut now = before.clone();
        now.set_override("other", "step=a");
        now.set_list_override("other list", rows_of(&[]));
        now.set_override("list", "kind=wide");
        now.set_list_override("list", rows_of(&[]));
        assert_eq!(
            changes(&before, &now),
            Some(vec![
                ("list".to_string(), StructuralChange::Variant),
                ("other".to_string(), StructuralChange::Variant),
                ("other list".to_string(), StructuralChange::List),
            ])
        );
    }

    #[test]
    fn test_structural_changes_of_another_kind_build_the_tree_again() {
        let mut before = RenderCustomizations::new();
        before.set_override("panel", "step=a");
        before.set_list_override("list", rows_of(&[("1", "state=default")]));
        before.set_text_content("title", "a title");

        let mut gone = before.clone();
        gone.set_display("title", DisplayState::Gone);
        assert_eq!(changes(&before, &gone), None, "a node that is gone");
        assert_eq!(changes(&gone, &before), None, "a node that is back");

        let mut text = before.clone();
        text.set_text_content("caption", "a caption");
        assert_eq!(changes(&before, &text), None, "a text that is new");
        assert_eq!(changes(&text, &before), None, "a text that is no more");

        let mut size = before.clone();
        size.set_node_size_override("panel", NodeSizeOverride::new(Some(1.0), Some(1.0)));
        assert_eq!(changes(&before, &size), None, "a size");

        // the design's own views come back with a tree built again only
        let mut no_variant = RenderCustomizations::new();
        no_variant.set_list_override("list", rows_of(&[("1", "state=default")]));
        no_variant.set_text_content("title", "a title");
        assert_eq!(changes(&before, &no_variant), None, "a variant that is no more");

        let mut no_list = RenderCustomizations::new();
        no_list.set_override("panel", "step=a");
        no_list.set_text_content("title", "a title");
        assert_eq!(changes(&before, &no_list), None, "a list that is no more");

        // a change that the tree takes in place, together with one that it does not
        let mut both = gone.clone();
        both.set_override("panel", "step=b");
        assert_eq!(changes(&before, &both), None);
    }

    #[test]
    fn test_structural_changes_inside_a_list_item_change_the_list() {
        use customizations::render_customizations::{ListItem, NodeSelector};
        let list = |text: Option<&str>, opacity: f32| {
            let mut item = RenderCustomizations::new();
            if let Some(text) = text {
                item.set_text_content("label", text);
            }
            item.set_opacity("label", opacity);
            let mut customizations = RenderCustomizations::new();
            customizations.set_list_override(
                "list",
                ListCustomization::new(vec![ListItem::new(
                    "1".to_string(),
                    "1".to_string(),
                    NodeSelector::simple_node("row"),
                    item,
                )]),
            );
            customizations
        };
        let before = list(Some("a"), 1.0);
        assert_eq!(changes(&before, &list(Some("b"), 0.5)), Some(vec![]), "a text, an opacity");
        assert_eq!(
            changes(&before, &list(None, 1.0)),
            Some(vec![("list".to_string(), StructuralChange::List)]),
            "the item has no text any more: it is cloned again"
        );
    }
}
