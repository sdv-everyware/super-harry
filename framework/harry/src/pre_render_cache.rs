use std::collections::hash_map::DefaultHasher;
use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, Mutex};

use har_graphics_types::normalize_f32;

use crate::design_tokens_and_variables::local_variable_collection::LocalVariableCollection;
use crate::design_tokens_and_variables::DesignTokensAndVariables;
use crate::pre_renderer::layout::DynamicLayout;
use customizations::render_customizations::RenderCustomizations;
use customizations::Customized;
use squoosh::view::SquooshView;

/// A type alias for the persistent baseline cache mapping text view unique IDs
/// to typographic baselines.
pub type BaselineCache = Arc<Mutex<HashMap<u32, f32>>>;

/// The texts the layout helper measured, kept from frame to frame, see `MeasuredTexts`.
pub type MeasuredTextCache = Arc<Mutex<MeasuredTexts>>;

/// What the layout helper measured for a text: its content, its style and the area it was
/// given say what comes out, so the same three are not measured twice.
///
/// A layout of the whole tree asks for every text of the screen, most of them more than
/// once, and a tree that is built again asks for all of them again although nearly all say
/// what they said. Measuring is the layout's main cost: a text costs a paragraph of the
/// text engine.
///
/// Fonts loaded later change what a text measures: the helper's font generation is part of
/// what is kept, and another generation starts anew.
#[derive(Default)]
pub struct MeasuredTexts {
    generation: u64,
    /// By content: the styles and areas it was measured with.
    texts: HashMap<String, Vec<MeasuredText>>,
    kept: usize,
}

struct MeasuredText {
    style: Arc<squoosh::drawable::style::Style>,
    area: [u32; 4],
    measurement: har_platform_api::looper::TextMeasurement,
}

impl MeasuredTexts {
    /// More than a screen has, with what a clock and a scrolled list add over time. Reached,
    /// everything goes: the texts of the screen are measured once more.
    const KEPT_AT_MOST: usize = 4096;

    fn area_bits(area: &squoosh::drawable::bounds::Rect) -> [u32; 4] {
        [area.x.to_bits(), area.y.to_bits(), area.width.to_bits(), area.height.to_bits()]
    }

    /// What `text` measured with `style` in `area` under the fonts of `generation`, if it
    /// was measured.
    pub(crate) fn get(
        &mut self,
        generation: u64,
        text: &str,
        style: &Arc<squoosh::drawable::style::Style>,
        area: &squoosh::drawable::bounds::Rect,
    ) -> Option<har_platform_api::looper::TextMeasurement> {
        if self.generation != generation {
            self.texts.clear();
            self.kept = 0;
            self.generation = generation;
            return None;
        }
        let area = Self::area_bits(area);
        self.texts.get(text)?.iter().find_map(|kept| {
            (kept.area == area && (Arc::ptr_eq(&kept.style, style) || *kept.style == **style))
                .then_some(kept.measurement)
        })
    }

    /// Keeps what `text` measured with `style` in `area` under the fonts of `generation`.
    pub(crate) fn keep(
        &mut self,
        generation: u64,
        text: &str,
        style: &Arc<squoosh::drawable::style::Style>,
        area: &squoosh::drawable::bounds::Rect,
        measurement: har_platform_api::looper::TextMeasurement,
    ) {
        if self.generation != generation || self.kept >= Self::KEPT_AT_MOST {
            self.texts.clear();
            self.kept = 0;
            self.generation = generation;
        }
        self.texts.entry(text.to_string()).or_default().push(MeasuredText {
            style: style.clone(),
            area: Self::area_bits(area),
            measurement,
        });
        self.kept += 1;
    }
}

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
/// - **Animation State:** When a frame builds a new tree, the running animations of the old
///   one move over (the old tree is the previous frame's state for that one frame).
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
    ///
    /// A frame in which only lists have other items or nodes went or came back keeps the tree
    /// as well: those nodes are patched in it (`pre_renderer::patch`).
    pub tree: Option<SquooshView>,

    /// The customizations `tree` has its structure from, to see what a patch has to change.
    pub(crate) tree_customizations: Option<Arc<RenderCustomizations>>,

    /// The unique id of the next node that comes into `tree`.
    pub(crate) next_unique_id: u32,

    /// The computed layout from the previous frame.
    /// Reused if the resolved tree and root size match the current frame.
    pub cached_layout: Option<Arc<DynamicLayout>>,

    /// The width of the root node used for the last layout computation.
    pub last_root_width: f32,

    /// The height of the root node used for the last layout computation.
    pub last_root_height: f32,

    /// The ID of the root node requested in the last frame.
    pub last_root_node_id: String,

    /// The subtrees of `tree` the animation pass leaves out while nothing in them changes.
    pub(crate) still_subtrees: crate::pre_renderer::StillSubtrees,
    /// The entries of the still subtrees, which the display list pass copies instead of
    /// making them again.
    pub(crate) kept_entries: crate::pre_renderer::KeptEntries,

    /// A persistent cache mapping text view unique IDs to typographic baseline offsets
    /// across frames.
    pub baseline_cache: BaselineCache,
    /// What the layout helper measured for the texts, across frames and across trees.
    pub measured_texts: MeasuredTextCache,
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

/// Hashes what of a list item is structural: which node it is, and `structural`, the
/// structural hash of the customizations of what is in it.
fn hash_item_structure(
    item: &customizations::render_customizations::ListItem,
    structural: u64,
    hasher: &mut DefaultHasher,
) {
    item.unique_id().hash(hasher);
    item.node_selector().hash(hasher);
    structural.hash(hasher);
}

/// The structural hash of a list: two lists with the same one make the same nodes.
pub(crate) fn list_structure(
    list: &customizations::render_customizations::ListCustomization,
) -> u64 {
    let mut hasher = DefaultHasher::new();
    for item in list.items() {
        let structural = customization_hashes(item.render_customization()).structural;
        hash_item_structure(item, structural, &mut hasher);
    }
    hasher.finish()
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

/// The structural, display and content hashes of the customizations (`CustomizationHashes`).
///
/// Sorting is performed once to ensure stability and performance.
pub fn customization_hashes(customizations: &RenderCustomizations) -> CustomizationHashes {
    let mut structural_hasher = DefaultHasher::new();
    let mut display_hasher = DefaultHasher::new();
    let mut content_hasher = DefaultHasher::new();

    let mut entries: Vec<_> = customizations.iter().collect();
    entries.sort_unstable_by_key(|(k, _)| *k);

    for (key, collection) in entries {
        // --- Structural Layout Hashing ---
        let mut node_structural_hasher = DefaultHasher::new();
        let mut has_structural_layout = false;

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
                let item_hashes = customization_hashes(item.render_customization());
                hash_item_structure(item, item_hashes.structural, &mut node_structural_hasher);
                item.content_descriptor().hash(&mut items_display_hasher);
                item_hashes.display.hash(&mut items_display_hasher);
                key.hash(&mut content_hasher);
                item.unique_id().hash(&mut content_hasher);
                item_hashes.content.hash(&mut content_hasher);
            }
            list_display = Some(items_display_hasher.finish());
            has_structural_layout = true;
        }
        // A text: that the node has one is structural (the override pass sets it in the tree),
        // what it says is content (set in place, laid out again).
        if let Some(v) = collection.get_text() {
            "text".hash(&mut node_structural_hasher);
            has_structural_layout = true;
            key.hash(&mut content_hasher);
            v.hash(&mut content_hasher);
        }
        if let Some(v) = collection.get_image_content() {
            v.hash(&mut node_structural_hasher);
            has_structural_layout = true;
        }
        if let Some(v) = collection.get_node_size_override() {
            v.hash(&mut node_structural_hasher);
            has_structural_layout = true;
        }

        if let Some(v) = collection.get_display() {
            if v == customizations::render_customizations::DisplayState::Gone {
                "Gone".hash(&mut node_structural_hasher);
                has_structural_layout = true;
            }
        }

        if has_structural_layout {
            key.hash(&mut structural_hasher);
            node_structural_hasher.finish().hash(&mut structural_hasher);
        }

        // --- Display Hashing ---
        let mut node_display_hasher = DefaultHasher::new();
        let mut has_display = false;

        if let Some(v) = collection.get_visibility() {
            v.hash(&mut node_display_hasher);
            has_display = true;
        }
        if let Some(v) = collection.get_opacity() {
            normalize_f32(v).hash(&mut node_display_hasher);
            has_display = true;
        }
        if let Some(v) = collection.get_meter_value() {
            normalize_f32(v).hash(&mut node_display_hasher);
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
            v.hash(&mut node_display_hasher);
            has_display = true;
        }
        if let Some(v) = collection.get_debug_outline() {
            v.hash(&mut node_display_hasher);
            has_display = true;
        }
        // Display, not structural: the position override is only applied as a translation
        // when the display list is generated (generation.rs); the layout never reads it.
        // Hashed as structural it made every frame of a moving panel rebuild the resolved
        // tree and rerun the whole layout.
        if let Some(v) = collection.get_node_position_override() {
            v.hash(&mut node_display_hasher);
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

        if has_display {
            key.hash(&mut display_hasher);
            node_display_hasher.finish().hash(&mut display_hasher);
        }
    }

    CustomizationHashes {
        structural: structural_hasher.finish(),
        display: display_hasher.finish(),
        content: content_hasher.finish(),
    }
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
        assert_ne!(customization_hashes(&c3).structural, h1.structural, "another node with a text: structural");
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

    #[test]
    fn test_list_customization_hash_changes() {
        use customizations::render_customizations::{ListItem, NodeSelector};

        let mut c1 = RenderCustomizations::new();
        c1.set_list_override("list", ListCustomization::new(vec![]));

        let mut c2 = RenderCustomizations::new();
        c2.set_list_override(
            "list",
            ListCustomization::new(vec![ListItem::new(
                "item1".to_string(),
                "desc1".to_string(),
                NodeSelector::simple_node("node1"),
                RenderCustomizations::new(),
            )]),
        );

        let (struct1, _) = compute_customization_hashes(&c1);
        let (struct2, disp2) = compute_customization_hashes(&c2);
        assert_ne!(struct1, struct2, "List length change should affect structural hash");

        let mut c3 = RenderCustomizations::new();
        c3.set_list_override(
            "list",
            ListCustomization::new(vec![ListItem::new(
                "item1".to_string(),
                "desc2".to_string(),
                NodeSelector::simple_node("node1"),
                RenderCustomizations::new(),
            )]),
        );
        // The descriptor only needs a new display list (see compute_customization_hashes).
        let (struct3, disp3) = compute_customization_hashes(&c3);
        assert_eq!(struct2, struct3, "List item descriptor change keeps the structural hash");
        assert_ne!(disp2, disp3, "List item descriptor change should affect display hash");
    }

    #[test]
    fn test_float_normalization_hashing() {
        let mut c1 = RenderCustomizations::new();
        c1.set_node_size_override("node", NodeSizeOverride::new(Some(0.0), Some(1.0)));

        let mut c2 = RenderCustomizations::new();
        c2.set_node_size_override("node", NodeSizeOverride::new(Some(-0.0), Some(1.0)));

        let (struct1, _) = compute_customization_hashes(&c1);
        let (struct2, _) = compute_customization_hashes(&c2);
        assert_eq!(struct1, struct2, "0.0 and -0.0 must result in the same structural hash");

        let mut c3 = RenderCustomizations::new();
        c3.set_opacity("node", 0.0);

        let mut c4 = RenderCustomizations::new();
        c4.set_opacity("node", -0.0);

        let (_, disp3) = compute_customization_hashes(&c3);
        let (_, disp4) = compute_customization_hashes(&c4);
        assert_eq!(disp3, disp4, "0.0 and -0.0 opacity must result in the same display hash");
    }

    #[test]
    fn test_animation_override_hash_changes() {
        use customizations::AnimationOverride;
        use harry_animation::animations::Animations;
        use harry_animation::api::RepeatType;
        use harry_animation::smooth_animation::{Easing, SmoothAnimation};
        use std::time::Duration;

        let anim1 = Animations::Smooth(SmoothAnimation::new(
            Duration::from_millis(100),
            RepeatType::NoRepeat,
            Easing::linear(),
        ));
        let mut c1 = RenderCustomizations::new();
        c1.set_animation_override(
            "node",
            AnimationOverride::new_custom(Some(Duration::from_secs(1)), anim1.clone()),
        );

        let mut c2 = RenderCustomizations::new();
        c2.set_animation_override(
            "node",
            AnimationOverride::new_custom(Some(Duration::from_secs(2)), anim1.clone()),
        );

        let (_, disp1) = compute_customization_hashes(&c1);
        let (_, disp2) = compute_customization_hashes(&c2);
        assert_ne!(disp1, disp2, "Animation initial delay change should affect display hash");
    }

    #[test]
    fn test_debug_outline_hash_changes() {
        use har_graphics_types::Color;

        let mut c1 = RenderCustomizations::new();
        c1.set_debug_outline("node", Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 });

        let mut c2 = RenderCustomizations::new();
        c2.set_debug_outline("node", Color { r: 0.0, g: 1.0, b: 0.0, a: 1.0 });

        let (_, disp1) = compute_customization_hashes(&c1);
        let (_, disp2) = compute_customization_hashes(&c2);
        assert_ne!(disp1, disp2, "Debug outline color change should affect display hash");
    }
}

#[cfg(test)]
mod measured_texts_tests {
    use super::*;
    use har_platform_api::looper::TextMeasurement;
    use squoosh::drawable::bounds::{Rect, Size};
    use squoosh::drawable::style::Style;

    fn measurement(width: f32) -> TextMeasurement {
        TextMeasurement { size: Size::new(width, 20.0), baseline: 15.0 }
    }

    #[test]
    fn a_text_is_kept_for_its_content_its_style_and_its_area() {
        let mut measured = MeasuredTexts::default();
        let style = Arc::new(Style::default());
        let area = Rect::new(0.0, 0.0, 200.0, 40.0);
        measured.keep(0, "Kitchen", &style, &area, measurement(70.0));

        // The same three, also with a style that is another copy of the same values.
        assert_eq!(measured.get(0, "Kitchen", &style, &area), Some(measurement(70.0)));
        let copy = Arc::new(Style::default());
        assert_eq!(measured.get(0, "Kitchen", &copy, &area), Some(measurement(70.0)));

        // Another content, another style, another area: each is measured.
        assert_eq!(measured.get(0, "Bedroom", &style, &area), None);
        let faint = Arc::new(Style { opacity: 0.5, ..Style::default() });
        assert_eq!(measured.get(0, "Kitchen", &faint, &area), None);
        let narrow = Rect::new(0.0, 0.0, 50.0, 40.0);
        assert_eq!(measured.get(0, "Kitchen", &style, &narrow), None);
    }

    #[test]
    fn other_fonts_measure_every_text_again() {
        let mut measured = MeasuredTexts::default();
        let style = Arc::new(Style::default());
        let area = Rect::new(0.0, 0.0, 200.0, 40.0);
        measured.keep(0, "Kitchen", &style, &area, measurement(70.0));

        assert_eq!(measured.get(1, "Kitchen", &style, &area), None, "fonts were loaded since");
        measured.keep(1, "Kitchen", &style, &area, measurement(90.0));
        assert_eq!(measured.get(1, "Kitchen", &style, &area), Some(measurement(90.0)));
    }

    #[test]
    fn what_is_kept_has_an_end() {
        let mut measured = MeasuredTexts::default();
        let style = Arc::new(Style::default());
        let area = Rect::new(0.0, 0.0, 200.0, 40.0);
        for second in 0..=MeasuredTexts::KEPT_AT_MOST {
            measured.keep(0, &second.to_string(), &style, &area, measurement(10.0));
        }
        assert_eq!(measured.kept, 1, "full, it starts anew with the text that came");
        assert_eq!(measured.get(0, "0", &style, &area), None);
        let last = MeasuredTexts::KEPT_AT_MOST.to_string();
        assert_eq!(measured.get(0, &last, &style, &area), Some(measurement(10.0)));
    }
}
