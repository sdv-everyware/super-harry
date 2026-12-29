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

use crate::pre_renderer::PreRenderer;
use customizations::render_customizations::{DisplayState, NodeSelector, RenderCustomizations};
use customizations::Customized;
use dc_bundle::definition::NodeQuery;
use squoosh::overrides::SquooshComponentInfo;
use squoosh::repository::SquooshVariantRepository;
use squoosh::view::SquooshView;
use std::sync::Arc;

impl<'a> PreRenderer<'a> {
    /// Performs all override customizations (variant swaps, list expansion,
    /// text/style overrides) on the given view tree.
    ///
    /// This method modifies the `squoosh_view` in place. It handles:
    /// - Swapping component instances with their specified variants.
    /// - Expanding list items based on list customizations.
    /// - Applying text and style overrides.
    ///
    /// # Arguments
    ///
    /// * `squoosh_view` - The view tree to apply overrides to.
    /// * `new_uid_start` - A counter for generating unique IDs for new nodes
    ///   created during expansion (e.g. list items).
    pub fn perform_overrides(&mut self, squoosh_view: &mut SquooshView, new_uid_start: &mut u32) {
        self.perform_overrides_recursive(squoosh_view, new_uid_start, false);
        self.apply_component_overrides(squoosh_view);
    }

    pub(super) fn perform_overrides_recursive(
        &mut self,
        squoosh_view: &mut SquooshView,
        new_uid_start: &mut u32,
        has_parent_component: bool,
    ) {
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

            // Check if the node is in the repository.
            // If not, try to lazy-load it from the document.
            if self.squoosh_repository.get_squoosh_variant(&query_string).is_none() {
                if let Some(view_proto) = self.doc.views.get(&query_string) {
                    self.squoosh_repository.ingest_view(
                        self.doc,
                        view_proto,
                        query_string.clone(),
                        &self.customizations,
                    );
                } else {
                    // If the specific variant view is not directly defined in the document's
                    // top-level views map (because variants are stored inside a ComponentSet
                    // view), locate the parent ComponentSet and ingest it. This recursively
                    // ingests and indexes all of its variant definitions.
                    let component_set_key =
                        NodeQuery::component_set(component.component_set_name.clone()).encode();
                    if let Some(component_set_view) = SquooshVariantRepository::find_component_set(
                        self.doc,
                        &component.component_set_name,
                    ) {
                        self.squoosh_repository.ingest_view(
                            self.doc,
                            component_set_view,
                            component_set_key,
                            &self.customizations,
                        );
                    }
                }
            }

            if let Some(variant_view) = self.squoosh_repository.get_squoosh_variant(&query_string) {
                // Use the new encapsulated method to perform the swap
                squoosh_view.swap_with_variant(variant_view, has_parent_component);
                // Two instances of one variant would share the ids of the nodes in it, and the
                // layout and what is kept from frame to frame are found by id.
                for child in squoosh_view.children_mut() {
                    *new_uid_start = Self::bump_list_item_uid(child, *new_uid_start);
                }
            } else {
                panic!(
                    "Could not find node {:?} in SquooshVariantRepository (variant: {:?}, query_string: {:?}), component: {:?}",
                    squoosh_view.node_name(),
                    &variant_name,
                    &query_string,
                    &component.component_set_name
                );
            }
        }

        self.expand_list(squoosh_view, new_uid_start);

        let is_component_instance = squoosh_view.component_info().is_some();
        let child_has_parent_component = has_parent_component || is_component_instance;

        // Recursively perform overrides on this view's children.
        for child in squoosh_view.children_mut() {
            self.perform_overrides_recursive(child, new_uid_start, child_has_parent_component);
        }
    }

    /// Gives a node with a list customization the items of the list as its children, with
    /// unique ids of their own. The overrides of the items are not applied yet.
    pub(super) fn expand_list(&mut self, squoosh_view: &mut SquooshView, new_uid_start: &mut u32) {
        let view_customization = self.customizations.get(squoosh_view.node_name());
        // When a list customization was specified, clear the existing children and add
        // the listed nodes in the same order.
        if let Some(list_customization) = view_customization.get_list_customization() {
            let mut current_children = squoosh_view.take_children();
            current_children.clear();

            for item in list_customization.items() {
                let node_selector = item.node_selector();
                let query_string = match node_selector {
                    NodeSelector::None => continue,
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
                        if let NodeSelector::ComponentWithVariant { component_id, .. } =
                            node_selector
                        {
                            // Use the standard key for the repository.
                            let component_set_key =
                                NodeQuery::component_set(component_id.clone()).encode();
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

                if let Some(view_to_clone) =
                    self.squoosh_repository.get_squoosh_variant(&query_string)
                {
                    let mut cloned_view = view_to_clone.clone();
                    // Reassign new UIDs for the cloned node and its children.
                    *new_uid_start = Self::bump_list_item_uid(&mut cloned_view, *new_uid_start);

                    // Renaming is required for the animation system to correctly match list items
                    // across frames. Using the parent list's node_name and the item's unique ID
                    // ensures uniqueness across different lists and within the same list.
                    let new_name =
                        format!("{}@$List-{}", squoosh_view.node_name(), item.unique_id());
                    cloned_view.set_node_name(new_name);

                    current_children.push(cloned_view);
                } else {
                    panic!(
                        "Could not find node with selector {:?} for list customization \
                         in view {:?}",
                        node_selector,
                        squoosh_view.node_name()
                    );
                }
            }
            squoosh_view.set_children(current_children);
        }
    }

    fn apply_component_overrides(&self, squoosh_view: &mut SquooshView) {
        self.apply_component_overrides_recursive(squoosh_view, &[]);
    }

    pub(super) fn apply_component_overrides_recursive(
        &self,
        squoosh_view: &mut SquooshView,
        component_stack: &[SquooshComponentInfo],
    ) {
        let view_customization = self.customizations.get(squoosh_view.node_name());

        // If the view is explicitly set to "gone", treat it as display: none.
        // This ensures it takes up no space during the layout pass (Pass 3).
        if let Some(DisplayState::Gone) = view_customization.get_display() {
            squoosh_view.set_gone(true);
        }

        if let Some(text_override) = view_customization.get_text() {
            squoosh_view.set_text(text_override.clone());
        }

        // Build stack of active component infos for this node and its children.
        // Component info is only cloned when entering a component instance root, avoiding
        // borrow conflicts with squoosh_view.
        let current_info = squoosh_view.component_info().cloned();
        let mut local_stack;
        let active_stack = if let Some(info) = current_info {
            local_stack = Vec::with_capacity(component_stack.len() + 1);
            local_stack.extend_from_slice(component_stack);
            local_stack.push(info);
            &local_stack[..]
        } else {
            component_stack
        };

        // Apply style overrides from active component infos in hierarchy order.
        // Inner component defaults apply first, then parent/outer component overrides
        // apply on top to ensure parent overrides are preserved across nested subtrees.
        for component_info in active_stack.iter().rev() {
            if let Some(overrides_table) =
                component_info.overrides_table.get(squoosh_view.node_name())
            {
                if let Some(style_override) = &overrides_table.style {
                    squoosh_view.apply_style_override(style_override.clone());
                }
            }
        }

        // Recursively apply overrides to children.
        for child in squoosh_view.children_mut() {
            self.apply_component_overrides_recursive(child, active_stack);
        }
    }

    /// Assigns new unique IDs to a SquooshView and its children, starting from
    /// a given UID.
    ///
    /// This function is used to assign new UIDs to views that are cloned when a
    /// list customization is applied. It recursively traverses the
    /// SquooshView tree, assigning a new UID to each view and returning the
    /// next available UID.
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

/// Sets the texts of `customizations` in a resolved tree in place, as the overrides pass sets
/// them when it builds the tree: a text in a list item from the item's customizations first,
/// then the global ones (as the text helper resolves it for measuring and drawing). Returns
/// the nodes whose text changed, each with the customizations of the item it is in (None
/// outside items), for `DynamicLayout::relayout_texts`.
pub(crate) fn set_texts(
    view: &mut SquooshView,
    customizations: &RenderCustomizations,
) -> Vec<(u32, Option<Arc<RenderCustomizations>>)> {
    // `item` is the table of the list item the node is in. `shared` is that table behind an
    // Arc, as the layout's measure function takes it, made when the first text of the item
    // changes: most frames that change a text change one (a clock), and a copy of the table
    // of every item of every list for it was most of this pass.
    fn visit(
        view: &mut SquooshView,
        global: &RenderCustomizations,
        item: Option<&RenderCustomizations>,
        shared: &mut Option<Arc<RenderCustomizations>>,
        changed: &mut Vec<(u32, Option<Arc<RenderCustomizations>>)>,
    ) {
        let name = view.node_name();
        let text = item
            .and_then(|item| item.get(name))
            .or_else(|| global.get(name))
            .and_then(|customization| customization.get_text())
            .filter(|text| view.text().is_some_and(|current| current != *text));
        let items = item
            .unwrap_or(global)
            .get(name)
            .and_then(|customization| customization.get_list_customization())
            .map(|list| list.items());
        if let Some(text) = text {
            view.set_text(text.clone());
            let table =
                item.map(|item| shared.get_or_insert_with(|| Arc::new(item.clone())).clone());
            changed.push((view.unique_id(), table));
        }
        for (index, child) in view.children_mut().enumerate() {
            match items.and_then(|items| items.get(index)) {
                Some(list_item) => {
                    visit(child, global, Some(list_item.render_customization()), &mut None, changed)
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

        // Variant B with distinct style and variant name to verify swap and
        // preservation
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

        // Verify that properties from VariantB were swapped, and identity (name/ID) was
        // preserved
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

        // new_uid_start is only incremented for the children of the variant, it has none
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
    fn test_nested_component_overrides_stack() {
        let mut squoosh_variant_repository = SquooshVariantRepository::new(None);
        let doc = DesignComposeDefinition::default();

        // Inner component root
        let mut inner_info = SquooshComponentInfo {
            id: "inner_id".to_string(),
            name: "InnerComponent".to_string(),
            component_set_name: "".to_string(),
            overrides_table: HashMap::new(),
        };
        let inner_override = squoosh::overrides::SquooshComponentOverrides {
            style: Some(squoosh::drawable::style_override::StyleOverride {
                opacity: Some(0.8),
                ..Default::default()
            }),
            ..Default::default()
        };
        inner_info.overrides_table.insert("SubNode".to_string(), inner_override);

        let mut inner_component_view = new_squoosh_rect_view("InnerInstance", 20, Some(inner_info));
        let sub_node_view = new_squoosh_rect_view("SubNode", 21, None);
        inner_component_view.set_children(vec![sub_node_view]);

        // Outer component root which overrides SubNode's opacity to 0.2
        let mut outer_info = SquooshComponentInfo {
            id: "outer_id".to_string(),
            name: "OuterComponent".to_string(),
            component_set_name: "".to_string(),
            overrides_table: HashMap::new(),
        };
        let outer_override = squoosh::overrides::SquooshComponentOverrides {
            style: Some(squoosh::drawable::style_override::StyleOverride {
                opacity: Some(0.2),
                ..Default::default()
            }),
            ..Default::default()
        };
        outer_info.overrides_table.insert("SubNode".to_string(), outer_override);

        let mut outer_component_view = new_squoosh_rect_view("OuterInstance", 10, Some(outer_info));
        let outer_children = vec![inner_component_view];
        outer_component_view.set_children(outer_children);

        let prerenderer = create_test_prerenderer(
            &doc,
            RenderCustomizations::new(),
            &mut squoosh_variant_repository,
        );

        prerenderer.apply_component_overrides(&mut outer_component_view);

        // Verify SubNode received outer component's override (0.2) over inner default (0.8)
        let inner_child = &outer_component_view.children()[0];
        let sub_node_child = &inner_child.children()[0];
        assert_eq!(sub_node_child.node_name(), "SubNode");
        assert_eq!(sub_node_child.style().opacity, 0.2);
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
        assert_eq!(ids, vec![6, 4], "the title (global) and the label (item); 'other' is unchanged");
        assert!(changed[0].1.is_none(), "the title is outside items");
        assert!(changed[1].1.as_ref().is_some_and(|c| c.get("label").get_text().is_some()), "the label with its item");
        assert_eq!(root.children()[0].text().unwrap(), "07:31");
        assert_eq!(root.children()[1].children()[0].children()[0].text().unwrap(), "new");
        assert!(set_texts(&mut root, &customizations).is_empty(), "nothing changes the second time");
    }

    #[test]
    fn test_set_texts_copies_the_table_of_an_item_only_for_its_changed_texts() {
        use crate::pre_renderer::alloc_count::count_allocations;
        use customizations::render_customizations::ListItem;
        use squoosh::drawable::drawable::Drawable;
        use squoosh::view::SquooshViewBuilder;
        let text = |name: &str, id: u32| {
            SquooshViewBuilder::new()
                .node_name(name.into())
                .unique_id(id)
                .drawable(Drawable::Text { content: "old".to_string(), res_name: None })
                .build()
        };
        // A list of two rows, each with two texts.
        let row = |name: &str, id: u32| {
            let mut row = new_squoosh_rect_view(name, id, None);
            row.set_children(vec![text("label", id + 1), text("value", id + 2)]);
            row
        };
        let mut list = new_squoosh_rect_view("list", 2, None);
        list.set_children(vec![row("list@$List-a", 10), row("list@$List-b", 20)]);
        let mut root = new_squoosh_rect_view("root", 1, None);
        root.set_children(vec![list]);

        let item = |id: &str, label: &str, value: &str| {
            let mut texts = RenderCustomizations::new();
            texts.set_text_content("label", label);
            texts.set_text_content("value", value);
            ListItem::new(id.to_string(), id.to_string(), NodeSelector::simple_node("row"), texts)
        };
        let mut customizations = RenderCustomizations::new();
        customizations.set_list_override(
            "list",
            ListCustomization::new(vec![item("a", "new", "new too"), item("b", "old", "old")]),
        );

        // Both texts of row a change and are measured with the table of their row: one
        // table for the two. Row b keeps its texts.
        let changed = set_texts(&mut root, &customizations);
        assert_eq!(changed.iter().map(|(id, _)| *id).collect::<Vec<_>>(), [11, 12]);
        let tables: Vec<_> = changed.iter().filter_map(|(_, table)| table.as_ref()).collect();
        assert_eq!(tables.len(), 2, "each with the table of its item");
        assert!(Arc::ptr_eq(tables[0], tables[1]), "the same table");
        assert_eq!(tables[0].get("label").get_text().map(String::as_str), Some("new"));

        // A frame whose texts are as they were copies nothing: no table of an item and no
        // name of a node. Most frames that change a text change one, in one place.
        let (changed, allocations) = count_allocations(|| set_texts(&mut root, &customizations));
        assert!(changed.is_empty(), "nothing changes the second time");
        assert_eq!(allocations, 0, "blocks allocated for texts that did not change");
    }
}
