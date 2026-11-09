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
use customizations::AnimationSpec;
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

    /// Inserts a view into the repository.
    pub fn insert(&mut self, key: String, view: SquooshView) {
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
        format!("{}:{}", component_set_name, variant_name)
    }

    /// Retrieves a SquooshView variant from the repository using the component set and variant names.
    pub fn get_squoosh_variant(&self, query_string: &String) -> Option<&SquooshView> {
        self.variants.get(query_string)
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
        // The DesignComposeDefinition stores views with encoded keys (e.g., "name:root_node").
        // We need to encode the raw root_node_id to find it.
        let key = NodeQuery::name(root_node_id).encode();

        // Get the root view to start traversal
        let Some(root_view) = doc.views.get(&key) else {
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
                                let key = format!(
                                    "{}:{}",
                                    variant_component_info.component_set_name,
                                    variant_component_info.name
                                );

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
        assert!(repository.get("MyComponentSet:Default").is_some());
        assert!(repository.get("MyComponentSet:Pressed").is_some());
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
        assert!(repository.get("OuterCompSet:OuterVariant").is_some());
        assert!(repository.get("NestedCompSet:NestedVariant").is_some());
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
        assert!(repository.get("LoopCompSet:VariantA").is_some());
        assert!(repository.get("LoopCompSet:VariantB").is_some());
    }
}
