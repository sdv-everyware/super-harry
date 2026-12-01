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

use crate::conversion::to_squoosh_view;
use crate::view::SquooshView;
use customizations::render_customizations::RenderCustomizations;
use customizations::{AnimationMatrix, AnimationSpec, Customized};

/// Error returned when the build_static_key buffer overflows.
#[derive(Debug)]
pub struct BufferOverflowError;
impl std::fmt::Display for BufferOverflowError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "BufferOverflowError")
    }
}
impl std::error::Error for BufferOverflowError {}

/// A key for transition lookups using Small-Buffer Optimization (SBO) to avoid heap allocations
/// for strings <= 256 bytes (99.9% of Figma variants), falling back to heap allocation if exceeded.
#[allow(clippy::large_enum_variant)]
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum TransitionLookupKey {
    /// Inlined stack-allocated buffer for keys up to 256 bytes.
    Stack {
        /// Fixed-size stack buffer.
        buf: [u8; 256],
        /// Valid string length in bytes.
        len: usize,
    },
    /// Heap-allocated fallback for keys longer than 256 bytes.
    Heap(String),
}

impl TransitionLookupKey {
    /// Returns the string slice representation of the key.
    pub fn as_str(&self) -> &str {
        match self {
            Self::Stack { buf, len } => std::str::from_utf8(&buf[..*len]).unwrap_or(""),
            Self::Heap(s) => s.as_str(),
        }
    }
}

impl std::borrow::Borrow<str> for TransitionLookupKey {
    fn borrow(&self) -> &str {
        self.as_str()
    }
}

impl std::ops::Deref for TransitionLookupKey {
    type Target = str;
    fn deref(&self) -> &Self::Target {
        self.as_str()
    }
}

/// Builds a TransitionLookupKey for variant lookups avoiding heap allocations when <= 256 bytes.
pub fn build_transition_lookup_key(
    from: &str,
    to: &str,
    anim_name: Option<&str>,
) -> Result<TransitionLookupKey, BufferOverflowError> {
    let anim = anim_name.unwrap_or("Default");
    let len = from.len() + to.len() + anim.len() + 2;
    if len > 256 {
        let mut s = String::with_capacity(len);
        s.push_str(from);
        s.push('\x1f');
        s.push_str(to);
        s.push('\x1f');
        s.push_str(anim);
        return Ok(TransitionLookupKey::Heap(s));
    }
    let mut key = TransitionLookupKey::Stack { buf: [0; 256], len: 0 };
    if let TransitionLookupKey::Stack { buf, len: key_len } = &mut key {
        buf[..from.len()].copy_from_slice(from.as_bytes());
        *key_len += from.len();
        buf[*key_len] = b'\x1f';
        *key_len += 1;
        buf[*key_len..*key_len + to.len()].copy_from_slice(to.as_bytes());
        *key_len += to.len();
        buf[*key_len] = b'\x1f';
        *key_len += 1;
        buf[*key_len..*key_len + anim.len()].copy_from_slice(anim.as_bytes());
        *key_len += anim.len();
    }
    Ok(key)
}
use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use dc_bundle::view::view_data::View_data_type;
use dc_bundle::view::View;
use std::collections::{HashMap, HashSet};

/// A repository for storing and retrieving pre-converted SquooshViews.
///
/// This repository is used to store the variants of components that are reachable
/// from the root view. It allows for efficient swapping of variants during the
/// render loop without needing to access the original Protobuf definition.
#[derive(Debug, Clone, Default)]
pub struct SquooshVariantRepository {
    /// A map of variant names (or keys) to their corresponding SquooshViews.
    /// The key is typically constructed from the component set name and the variant name.
    variants: HashMap<String, SquooshView>,
    /// The default animation spec to use when converting views.
    default_animation_spec: Option<AnimationSpec>,
}

impl SquooshVariantRepository {
    /// Creates a new, empty `SquooshVariantRepository`.
    pub fn new(default_animation_spec: Option<AnimationSpec>) -> Self {
        Self { variants: HashMap::new(), default_animation_spec }
    }

    fn normalize_variant_query_key(key: &str) -> Option<String> {
        if !key.starts_with("variant:") || !key.contains(", ") {
            return None;
        }
        let mut parts = key.splitn(2, '\x1f');
        let variant_part = parts.next()?;
        let parent_part = parts.next();

        let prefix_stripped = &variant_part["variant:".len()..];
        let mut props: Vec<&str> = prefix_stripped.split(", ").collect();
        let original = props.clone();
        props.sort_unstable();
        if props == original {
            return None;
        }
        let sorted_variant = props.join(", ");
        let mut normalized = format!("variant:{}", sorted_variant);
        if let Some(parent) = parent_part {
            normalized.push('\x1f');
            normalized.push_str(parent);
        }
        Some(normalized)
    }

    /// Inserts a view into the repository.
    pub fn insert(&mut self, key: String, view: SquooshView) {
        if let Some(normalized) = Self::normalize_variant_query_key(&key) {
            self.variants.insert(normalized, view.clone());
        }
        self.variants.insert(key, view);
    }

    /// Retrieves a view from the repository by its key.
    pub fn get(&self, key: &str) -> Option<&SquooshView> {
        self.variants.get(key)
    }

    /// Constructs the query string used to identify a component variant.
    /// This string is typically a concatenation of the component set name and the variant name.
    pub fn make_variant_query_string(
        &self,
        variant_name: String,
        component_set_name: String,
    ) -> String {
        NodeQuery::variant(variant_name.as_str(), component_set_name.as_str()).encode()
    }

    /// Retrieves a SquooshView variant from the repository using the component set and variant names.
    pub fn get_squoosh_variant(&self, query_string: &String) -> Option<&SquooshView> {
        self.variants.get(query_string).or_else(|| {
            Self::normalize_variant_query_key(query_string)
                .and_then(|norm| self.variants.get(&norm))
        })
    }

    /// Resolves an animation transition spec from an AnimationMatrix following the Fallback
    /// Cascade:
    /// 1. Custom Key: Check for explicit transition matching
    ///    (`source_variant` + `target_variant` + `animation_name`).
    /// 2. Default Transition: Fall back to default transition
    ///    (`source_variant` + `target_variant`).
    /// 3. Instant Swap: If no transition key exists in `.dcf`, safely fall back to instant variant
    ///    swap (returns `None`).
    pub fn resolve_transition_spec(
        matrix: &AnimationMatrix,
        from_variant: Option<&str>,
        to_variant: Option<&str>,
        animation_name: Option<&str>,
    ) -> Option<AnimationSpec> {
        let from_raw = from_variant.unwrap_or_default();
        let to_raw = to_variant.unwrap_or_default();
        let from = from_raw.rsplit('=').next().unwrap_or(from_raw);
        let to = to_raw.rsplit('=').next().unwrap_or(to_raw);

        if to.is_empty() {
            return None;
        }

        let index = matrix.get_index();

        let lookup = |key: &str| -> Option<AnimationSpec> { index.get(key).cloned() };
        let norm_from = from.rsplit('=').next().unwrap_or(from);
        let norm_to = to.rsplit('=').next().unwrap_or(to);

        // 1. Custom Key
        if let Some(anim_name) = animation_name {
            if !anim_name.is_empty() && anim_name != "Default" {
                for (f, t) in [(from, to), (norm_from, norm_to)] {
                    if let Ok(k) = build_transition_lookup_key(f, t, Some(anim_name)) {
                        if let Some(spec) = lookup(k.as_str()) {
                            return Some(spec);
                        }
                    }
                }
                for t in [to, norm_to] {
                    if let Ok(k) = build_transition_lookup_key("*", t, Some(anim_name)) {
                        if let Some(spec) = lookup(k.as_str()) {
                            return Some(spec);
                        }
                    }
                }
            }
        }

        // 2. Default Transition
        for (f, t) in [(from, to), (norm_from, norm_to)] {
            if let Ok(k) = build_transition_lookup_key(f, t, Some("Default")) {
                if let Some(spec) = lookup(k.as_str()) {
                    return Some(spec);
                }
            }
        }

        // 3. Fallback: Any transition from exact `from` -> `to` (even if named e.g.
        // "SportMode" or "EcoShift")
        if !from.is_empty() && from != "*" {
            for t in &matrix.transitions {
                let t_from = t.source_variant.rsplit('=').next().unwrap_or(&t.source_variant);
                let t_to = t.target_variant.rsplit('=').next().unwrap_or(&t.target_variant);
                if (t.source_variant == from && t.target_variant == to)
                    || (t_from == norm_from && t_to == norm_to)
                {
                    return Some(t.animation_spec.clone());
                }
            }
        }

        for t in [to, norm_to] {
            if let Ok(k) = build_transition_lookup_key("*", t, Some("Default")) {
                if let Some(spec) = lookup(k.as_str()) {
                    return Some(spec);
                }
            }
        }

        // 4. Instant Swap
        None
    }

    /// Populates the repository with all reachable SquooshView variants from the given
    /// DesignComposeDefinition, starting from the root_node_id.
    /// This is an additive operation.
    pub fn extend_from_root(
        &mut self,
        doc: &DesignComposeDefinition,
        root_node_id: &str,
        customizations: &RenderCustomizations,
    ) {
        // Eagerly build indexes for any AnimationMatrices provided right now
        // to prevent large heap allocations forming on the first frame of animation.
        for (_, collection) in customizations.iter() {
            if let Some(customizations::AnimationOverride::Matrix(matrix)) =
                collection.get_animation_customization()
            {
                matrix.build_index();
            }
        }

        let key = NodeQuery::name(root_node_id).encode();

        // Get the root view to start traversal
        let Some(root_view) = doc.views.get(&key) else {
            log::warn!("Root node {} (key: {}) NOT FOUND in document views", root_node_id, key);
            return; // Root node not found
        };

        self.ingest_view(doc, root_view, key, customizations);
    }

    /// Converts the given view to a SquooshView, inserts it into the repository with the given key,
    /// and recursively collects reachable variants.
    pub fn ingest_view(
        &mut self,
        doc: &DesignComposeDefinition,
        view: &View,
        key: String,
        customizations: &RenderCustomizations,
    ) {
        if self.get(&key).is_none() {
            let mut cloned_view = view.clone();
            let squoosh_view = to_squoosh_view(
                &mut cloned_view,
                &HashMap::new(),
                customizations,
                &self.default_animation_spec,
            );
            self.insert(key, squoosh_view);

            let mut visited_nodes: HashSet<u32> = HashSet::new();
            self.traverse_and_collect_variants(view, doc, &mut visited_nodes, customizations);
        }
    }

    /// Creates a new repository and populates it with all reachable SquooshView variants from the given
    /// DesignComposeDefinition, starting from the root_node_id.
    pub fn from_root(
        doc: &DesignComposeDefinition,
        root_node_id: &str,
        default_animation_spec: Option<AnimationSpec>,
        customizations: &RenderCustomizations,
    ) -> SquooshVariantRepository {
        let mut repository = SquooshVariantRepository::new(default_animation_spec);
        repository.extend_from_root(doc, root_node_id, customizations);
        repository
    }

    /// Helper to look up a component set view in the document, trying both "component_set:" and "name:" keys.
    pub fn find_component_set<'a>(
        doc: &'a DesignComposeDefinition,
        component_set_name: &str,
    ) -> Option<&'a View> {
        let component_set_query_string = NodeQuery::component_set(component_set_name).encode();
        doc.views
            .get(&component_set_query_string)
            .or_else(|| doc.views.get(&NodeQuery::name(component_set_name).encode()))
    }

    // Helper function to recursively traverse the view tree and collect variants.
    fn traverse_and_collect_variants(
        &mut self,
        view: &View,
        doc: &DesignComposeDefinition,
        visited_nodes: &mut HashSet<u32>,
        customizations: &RenderCustomizations,
    ) {
        if !visited_nodes.insert(view.unique_id) {
            // Already visited this node, prevent infinite recursion
            return;
        }

        if let Some(component_info) = view.component_info.as_ref() {
            // This is a component instance, find its variants by looking up the component set
            if let Some(component_set_view) =
                Self::find_component_set(doc, &component_info.component_set_name)
            {
                if let Some(view_data) = component_set_view.data.as_ref() {
                    if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
                        // Children of the component set view are the actual variants
                        for variant_view_proto in &container.children {
                            if let Some(variant_component_info) =
                                variant_view_proto.component_info.as_ref()
                            {
                                let key = NodeQuery::variant(
                                    variant_component_info.name.as_str(),
                                    variant_component_info.component_set_name.as_str(),
                                )
                                .encode();

                                if self.get(&key).is_none() {
                                    // Check if the variant exists as a top-level entry in doc.views.
                                    // This is preferred because doc.views entries may contain more accurate
                                    // layout information (e.g. Relative positioning) compared to the raw
                                    // children of the component set container.
                                    let variant_query = NodeQuery::variant(
                                        variant_component_info.name.clone(),
                                        variant_component_info.component_set_name.clone(),
                                    )
                                    .encode();

                                    let view_to_ingest =
                                        if let Some(doc_view) = doc.views.get(&variant_query) {
                                            doc_view
                                        } else {
                                            variant_view_proto
                                        };

                                    // Only insert if not already present
                                    // to_squoosh_view takes &mut View
                                    let mut cloned_variant_view = view_to_ingest.clone();
                                    let squoosh_variant = to_squoosh_view(
                                        &mut cloned_variant_view,
                                        // No replacements during initial repository population
                                        &HashMap::new(),
                                        customizations,
                                        &self.default_animation_spec,
                                    );
                                    self.insert(key.clone(), squoosh_variant);

                                    // Recursively traverse children of the variant view to find nested
                                    // components. Note: We must traverse the *ingested* view (view_to_ingest)
                                    // to ensure consistency, although for recursion structure, either should work
                                    // if they represent the same tree. Using view_to_ingest is safer.
                                    self.traverse_and_collect_variants(
                                        view_to_ingest,
                                        doc,
                                        visited_nodes,
                                        customizations,
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        // Traverse children of the current view (whether it's a component instance or a regular node)
        if let Some(view_data) = view.data.as_ref() {
            if let Some(View_data_type::Container(c)) = &view_data.view_data_type {
                for child_proto in &c.children {
                    // Recursively traverse.
                    self.traverse_and_collect_variants(
                        child_proto,
                        doc,
                        visited_nodes,
                        customizations,
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::testing::{create_test_doc, create_test_rect_shape, create_test_view};
    use dc_bundle::view::view_data::Container;
    use dc_bundle::view::ComponentInfo;
    use protobuf::MessageField;
    use std::collections::HashMap;

    #[test]
    fn test_populate_repository_basic_view_no_components() {
        let mut views = HashMap::new();
        let root_child_name = "Child1".to_string();

        let mut root_view = create_test_view("Root", 1);
        let mut root_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };
        root_container.children.push(create_test_view(&root_child_name, 2));
        root_view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(root_container)),
            ..Default::default()
        });

        views.insert(NodeQuery::name("Root").encode(), root_view);
        views.insert(root_child_name.clone(), create_test_view(&root_child_name, 2));
        let doc = create_test_doc(views);

        let repository = SquooshVariantRepository::from_root(
            &doc,
            "Root",
            None,
            &RenderCustomizations::default(),
        );
        assert_eq!(repository.variants.len(), 1, "Repository should contain the root view");
        assert!(repository.get("name:Root").is_some());
    }

    #[test]
    fn test_populate_repository_single_component_set() {
        let mut views = HashMap::new();

        // Define component set view (container of variants)
        let mut component_set_view = create_test_view("MyComponentSet", 100);
        let mut component_set_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };

        // Variant 1: "Default"
        let mut variant_default = create_test_view("Default", 10);
        variant_default.component_info = MessageField::some(ComponentInfo {
            id: "comp-id-default".to_string(),
            name: "Default".to_string(),
            component_set_name: "MyComponentSet".to_string(),
            ..Default::default()
        });
        component_set_container.children.push(variant_default.clone());
        views.insert("MyComponentSet:Default".to_string(), variant_default);

        // Variant 2: "Pressed"
        let mut variant_pressed = create_test_view("Pressed", 11);
        variant_pressed.component_info = MessageField::some(ComponentInfo {
            id: "comp-id-pressed".to_string(),
            name: "Pressed".to_string(),
            component_set_name: "MyComponentSet".to_string(),
            ..Default::default()
        });
        component_set_container.children.push(variant_pressed.clone());
        views.insert("MyComponentSet:Pressed".to_string(), variant_pressed);

        component_set_view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(component_set_container)),
            ..Default::default()
        });
        views.insert(NodeQuery::component_set("MyComponentSet").encode(), component_set_view);

        // Root view is an instance of MyComponentSet
        let mut root_view = create_test_view("RootInstance", 1);
        root_view.component_info = MessageField::some(ComponentInfo {
            id: "root-instance-id".to_string(),
            name: "RootInstance".to_string(),
            component_set_name: "MyComponentSet".to_string(),
            ..Default::default()
        });
        views.insert(NodeQuery::name("RootInstance").encode(), root_view);

        let doc = create_test_doc(views);
        let repository = SquooshVariantRepository::from_root(
            &doc,
            "RootInstance",
            None,
            &RenderCustomizations::default(),
        );

        assert_eq!(repository.variants.len(), 3);
        assert!(repository.get("name:RootInstance").is_some());
        log::debug!("KEYS: {:?}", repository.variants.keys());
        assert!(repository
            .get(&NodeQuery::variant("Default", "MyComponentSet").encode())
            .is_some());
        assert!(repository
            .get(&NodeQuery::variant("Pressed", "MyComponentSet").encode())
            .is_some());
    }

    #[test]
    fn test_populate_repository_nested_components() {
        let mut views = HashMap::new();

        // Nested Component Set: "NestedCompSet"
        let mut nested_comp_set_view = create_test_view("NestedCompSet", 200);
        let mut nested_comp_set_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };

        let mut nested_variant = create_test_view("NestedVariant", 20);
        nested_variant.component_info = MessageField::some(ComponentInfo {
            id: "nested-comp-id".to_string(),
            name: "NestedVariant".to_string(),
            component_set_name: "NestedCompSet".to_string(),
            ..Default::default()
        });
        nested_comp_set_container.children.push(nested_variant.clone());
        views.insert("NestedCompSet:NestedVariant".to_string(), nested_variant);
        nested_comp_set_view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(nested_comp_set_container)),
            ..Default::default()
        });
        views.insert(NodeQuery::component_set("NestedCompSet").encode(), nested_comp_set_view);

        // Outer Component Set: "OuterCompSet"
        let mut outer_comp_set_view = create_test_view("OuterCompSet", 100);
        let mut outer_comp_set_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };

        let mut outer_variant = create_test_view("OuterVariant", 10);
        outer_variant.component_info = MessageField::some(ComponentInfo {
            id: "outer-comp-id".to_string(),
            name: "OuterVariant".to_string(),
            component_set_name: "OuterCompSet".to_string(),
            ..Default::default()
        });
        // Outer variant contains an instance of NestedCompSet
        let mut outer_variant_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };
        outer_variant_container.children.push({
            let mut nested_instance = create_test_view("NestedInstance", 2);
            nested_instance.component_info = MessageField::some(ComponentInfo {
                id: "nested-instance-id".to_string(),
                name: "NestedInstance".to_string(),
                component_set_name: "NestedCompSet".to_string(),
                ..Default::default()
            });
            nested_instance
        });
        outer_variant.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(outer_variant_container)),
            ..Default::default()
        });
        outer_comp_set_container.children.push(outer_variant.clone());
        views.insert("OuterCompSet:OuterVariant".to_string(), outer_variant);
        outer_comp_set_view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(outer_comp_set_container)),
            ..Default::default()
        });
        views.insert(NodeQuery::component_set("OuterCompSet").encode(), outer_comp_set_view);

        // Root view is an instance of OuterCompSet
        let mut root_view = create_test_view("RootOuterInstance", 1);
        root_view.component_info = MessageField::some(ComponentInfo {
            id: "root-outer-instance-id".to_string(),
            name: "RootOuterInstance".to_string(),
            component_set_name: "OuterCompSet".to_string(),
            ..Default::default()
        });
        views.insert(NodeQuery::name("RootOuterInstance").encode(), root_view);

        let doc = create_test_doc(views);
        let repository = SquooshVariantRepository::from_root(
            &doc,
            "RootOuterInstance",
            None,
            &RenderCustomizations::default(),
        );

        assert_eq!(repository.variants.len(), 3);
        assert!(repository.get("name:RootOuterInstance").is_some());
        assert!(repository
            .get(&NodeQuery::variant("OuterVariant", "OuterCompSet").encode())
            .is_some());
        assert!(repository
            .get(&NodeQuery::variant("NestedVariant", "NestedCompSet").encode())
            .is_some());
    }

    #[test]
    fn test_populate_repository_avoid_reprocessing_visited_nodes() {
        let mut views = HashMap::new();

        // Define component set view (container of variants)
        let mut loop_comp_set_view = create_test_view("LoopCompSet", 300);
        let mut loop_comp_set_container =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };

        // Create a component set with two variants
        let mut variant_a = create_test_view("VariantA", 10);
        variant_a.component_info = MessageField::some(ComponentInfo {
            id: "comp-id-a".to_string(),
            name: "VariantA".to_string(),
            component_set_name: "LoopCompSet".to_string(),
            ..Default::default()
        });

        let mut variant_b = create_test_view("VariantB", 11);
        variant_b.component_info = MessageField::some(ComponentInfo {
            id: "comp-id-b".to_string(),
            name: "VariantB".to_string(),
            component_set_name: "LoopCompSet".to_string(),
            ..Default::default()
        });

        // Make variant A contain an instance of variant B
        let mut container_a =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };
        let mut instance_b_in_a = create_test_view("InstanceBInA", 12);
        instance_b_in_a.component_info = MessageField::some(ComponentInfo {
            id: "instance-b-id".to_string(),
            name: "InstanceBInA".to_string(),
            component_set_name: "LoopCompSet".to_string(),
            ..Default::default()
        });
        container_a.children.push(instance_b_in_a);
        variant_a.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(container_a)),
            ..Default::default()
        });
        loop_comp_set_container.children.push(variant_a.clone());
        views.insert("LoopCompSet:VariantA".to_string(), variant_a);

        // Make variant B contain an instance of variant A
        let mut container_b =
            Container { shape: MessageField::some(create_test_rect_shape()), ..Default::default() };
        let mut instance_a_in_b = create_test_view("InstanceAInB", 13);
        instance_a_in_b.component_info = MessageField::some(ComponentInfo {
            id: "instance-a-id".to_string(),
            name: "InstanceAInB".to_string(),
            component_set_name: "LoopCompSet".to_string(),
            ..Default::default()
        });
        container_b.children.push(instance_a_in_b);
        variant_b.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(container_b)),
            ..Default::default()
        });
        loop_comp_set_container.children.push(variant_b.clone());
        views.insert("LoopCompSet:VariantB".to_string(), variant_b);

        loop_comp_set_view.data = MessageField::some(dc_bundle::view::ViewData {
            view_data_type: Some(View_data_type::Container(loop_comp_set_container)),
            ..Default::default()
        });
        views.insert(NodeQuery::component_set("LoopCompSet").encode(), loop_comp_set_view);

        // Root view is an instance of VariantA
        let mut root_view = create_test_view("RootLoopInstance", 1);
        root_view.component_info = MessageField::some(ComponentInfo {
            id: "root-loop-id".to_string(),
            name: "RootLoopInstance".to_string(),
            component_set_name: "LoopCompSet".to_string(),
            ..Default::default()
        });
        views.insert(NodeQuery::name("RootLoopInstance").encode(), root_view);

        let doc = create_test_doc(views);
        let repository = SquooshVariantRepository::from_root(
            &doc,
            "RootLoopInstance",
            None,
            &RenderCustomizations::default(),
        );

        // Ensure both variants are in the repository, and no infinite loop occurred.
        assert_eq!(repository.variants.len(), 3);
        assert!(repository.get("name:RootLoopInstance").is_some());
        assert!(repository.get(&NodeQuery::variant("VariantA", "LoopCompSet").encode()).is_some());
        assert!(repository.get(&NodeQuery::variant("VariantB", "LoopCompSet").encode()).is_some());
    }

    #[test]
    fn test_build_transition_lookup_key_zero_allocation() {
        let key1 = build_transition_lookup_key("VariantA", "VariantB", Some("AlertPop")).unwrap();
        assert_eq!(key1.as_str(), "VariantA\x1fVariantB\x1fAlertPop");

        let key2 = build_transition_lookup_key("VariantA", "VariantB", None).unwrap();
        assert_eq!(key2.as_str(), "VariantA\x1fVariantB\x1fDefault");
    }

    #[test]
    fn test_build_transition_lookup_key_collision_freedom() {
        let k1 = build_transition_lookup_key("State1", "State2", Some("Anim")).unwrap();
        let k2 = build_transition_lookup_key("State1State2", "", Some("Anim")).unwrap();
        let k3 = build_transition_lookup_key("State1", "State2Anim", None).unwrap();
        assert_ne!(k1.as_str(), k2.as_str());
        assert_ne!(k1.as_str(), k3.as_str());
    }

    #[test]
    fn test_fallback_cascade_resolution() {
        use customizations::TransitionSpec;
        use har_types::animation::AnimationName;
        use harry_animation::animations::Animations;
        use harry_animation::api::RepeatType;
        use harry_animation::smooth_animation::{Easing, SmoothAnimation};
        use std::time::Duration;

        let custom_spec = AnimationSpec {
            initial_delay: None,
            animation: Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(100),
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
            interrupt_type: None,
            custom_timeline: None,
        };

        let default_spec = AnimationSpec {
            initial_delay: None,
            animation: Animations::Smooth(SmoothAnimation::new(
                Duration::from_millis(300),
                RepeatType::NoRepeat,
                Easing::linear(),
            )),
            interrupt_type: None,
            custom_timeline: None,
        };

        let matrix = AnimationMatrix::new(vec![
            TransitionSpec {
                source_variant: "StateA".to_string(),
                target_variant: "StateB".to_string(),
                animation_name: AnimationName::from("StateA->StateB:CustomAnim"),
                animation_spec: custom_spec.clone(),
            },
            TransitionSpec {
                source_variant: "StateA".to_string(),
                target_variant: "StateC".to_string(),
                animation_name: AnimationName::from("StateA->StateC:Default"),
                animation_spec: default_spec.clone(),
            },
        ]);

        // 1. Custom Key match
        let res1 = SquooshVariantRepository::resolve_transition_spec(
            &matrix,
            Some("StateA"),
            Some("StateB"),
            Some("CustomAnim"),
        );
        assert_eq!(res1, Some(custom_spec.clone()));

        // 2. Fall back to Default Transition when requested custom animation is not found
        let res2 = SquooshVariantRepository::resolve_transition_spec(
            &matrix,
            Some("StateA"),
            Some("StateC"),
            Some("NonExistentAnim"),
        );
        assert_eq!(res2, Some(default_spec));

        // 3. Fall back to direct (from, to) transition in matrix when no Default exists
        // for the pair and animation_name is None
        let res_direct = SquooshVariantRepository::resolve_transition_spec(
            &matrix,
            Some("#driving/shift-state=StateA"),
            Some("#driving/shift-state=StateB"),
            None,
        );
        assert_eq!(
            res_direct,
            Some(custom_spec),
            "Must match StateA -> StateB transition even when named and animation_name is None"
        );

        // 4. Fall back to Instant Swap (None) when no transition key exists in matrix / .dcf
        let res3 = SquooshVariantRepository::resolve_transition_spec(
            &matrix,
            Some("StateX"),
            Some("StateY"),
            Some("AnyAnim"),
        );
        assert_eq!(res3, None, "Missing animation key must fall back to instant swap (None)");
    }

    #[test]
    fn test_transition_lookup_key_borrow_trait() {
        use std::borrow::Borrow;
        let key = build_transition_lookup_key("VariantA", "VariantB", Some("Anim")).unwrap();
        let str_ref: &str = key.borrow();
        assert_eq!(str_ref, "VariantA\x1fVariantB\x1fAnim");
    }

    #[test]
    fn test_transition_lookup_key_buffer_overflow_safety() {
        let long_str = "a".repeat(120);
        let res1 = build_transition_lookup_key(&long_str, "b", Some("c"));
        assert!(res1.is_ok());
        assert!(matches!(res1.unwrap(), TransitionLookupKey::Stack { .. }));
        let res2 = build_transition_lookup_key(&long_str, "b".repeat(200).as_str(), Some("c"));
        assert!(res2.is_ok());
        assert!(matches!(res2.unwrap(), TransitionLookupKey::Heap(_)));
    }

    #[test]
    fn test_normalize_variant_query_key() {
        let key = "variant:#heartbeat=off, #debug=off\x1f#Welcome-ui";
        let norm = SquooshVariantRepository::normalize_variant_query_key(key);
        assert_eq!(norm, Some("variant:#debug=off, #heartbeat=off\x1f#Welcome-ui".to_string()));

        let key2 = "variant:#debug=off, #heartbeat=off\x1f#Welcome-ui";
        assert_eq!(SquooshVariantRepository::normalize_variant_query_key(key2), None);
    }
}
