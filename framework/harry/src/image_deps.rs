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

use dc_bundle::definition::NodeQuery;
use dc_bundle::design_compose_definition::DesignComposeDefinition;
use dc_bundle::view::view_data::View_data_type;
use dc_bundle::view::View;
use std::collections::HashSet;

/// Collect all unique image keys used in a view hierarchy, including children,
/// components, and all component variants.
pub(crate) fn collect_image_keys(
    root_view: &View,
    doc: &DesignComposeDefinition,
) -> HashSet<String> {
    let mut image_keys = HashSet::new();
    let mut visited = HashSet::new();
    collect_image_keys_recursive(root_view, doc, &mut image_keys, &mut visited);
    image_keys
}

/// Recursive helper to traverse the view tree and collect image keys.
fn collect_image_keys_recursive(
    view: &View,
    doc: &DesignComposeDefinition,
    image_keys: &mut HashSet<String>,
    visited: &mut HashSet<u32>,
) {
    if visited.contains(&view.unique_id) {
        return;
    }
    visited.insert(view.unique_id);

    // 1. Check the style of the current view for any image backgrounds.
    if let Some(style) = view.style.as_ref() {
        if let Some(node_style) = style.node_style.as_ref() {
            for background in &node_style.backgrounds {
                if background.has_image() {
                    let image = background.image();
                    if !image.key.is_empty() {
                        image_keys.insert(image.key.clone());
                    }
                }
            }
        }
    }

    // 2. Recurse into children if this view is a container.
    if let Some(view_data) = view.data.as_ref() {
        if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
            for child in &container.children {
                collect_image_keys_recursive(child, doc, image_keys, visited);
            }
        }
    }

    // 3. Handle component instances and their variants.
    if let Some(component_info) = view.component_info.as_ref() {
        let component_set_query = NodeQuery::component_set(&component_info.component_set_name);
        if let Some(component_set) = doc.views.get(&component_set_query.encode()) {
            if let Some(view_data) = component_set.data.as_ref() {
                if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
                    for child in &container.children {
                        collect_image_keys_recursive(child, doc, image_keys, visited);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use dc_bundle::background::background::Background_type;
    use dc_bundle::background::background::Image;
    use dc_bundle::background::Background;
    use dc_bundle::view::{ComponentInfo, ViewData};
    use dc_bundle::view_style::ViewStyle;

    fn new_view(name: &str, id: u32) -> View {
        let mut view = View::new();
        view.name = name.to_string();
        view.unique_id = id;
        view
    }

    fn view_with_image(name: &str, image_key: &str, id: u32) -> View {
        let mut view = new_view(name, id);
        let mut style = ViewStyle::new();
        let mut node_style = dc_bundle::node_style::NodeStyle::new();
        let mut background = Background::new();
        let mut image = Image::new();
        image.key = image_key.to_string();
        background.background_type = Some(Background_type::Image(image));
        node_style.backgrounds.push(background);
        style.node_style = Some(node_style).into();
        view.style = Some(style).into();
        view
    }

    #[test]
    fn test_collect_images() {
        let mut doc = DesignComposeDefinition::new();
        let mut id_counter = 0;

        // Child view with an image
        let child_view = view_with_image("child", "child_image", id_counter);
        id_counter += 1;

        // Parent view that contains the child
        let mut parent_view = new_view("parent", id_counter);
        id_counter += 1;
        let mut parent_container = dc_bundle::view::view_data::Container::new();
        parent_container.children.push(child_view);
        parent_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(parent_container)),
            ..Default::default()
        })
        .into();

        // A component with an image in its default state
        let main_component = view_with_image("my_component", "main_component_image", id_counter);
        id_counter += 1;

        // A variant of the component with another image
        let variant_view = view_with_image("variant", "variant_image", id_counter);
        id_counter += 1;

        // A component set that contains the main component and the variant
        let mut component_set_view = new_view("my_component_set", id_counter);
        id_counter += 1;
        let mut component_set_container = dc_bundle::view::view_data::Container::new();
        component_set_container.children.push(main_component.clone());
        component_set_container.children.push(variant_view.clone());
        component_set_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(component_set_container)),
            ..Default::default()
        })
        .into();
        doc.views.insert(NodeQuery::component_set("my_component_set").encode(), component_set_view);
        doc.views.insert(NodeQuery::name("my_component").encode(), main_component);
        doc.views.insert(NodeQuery::variant("variant1", "my_component_set").encode(), variant_view);

        // A view that is an instance of the component
        let mut component_instance = new_view("component_instance", id_counter);
        id_counter += 1;
        let mut component_info = ComponentInfo::new();
        component_info.name = "my_component".to_string();
        component_info.component_set_name = "my_component_set".to_string();
        component_instance.component_info = Some(component_info).into();

        // Root view that contains the parent and the component instance
        let mut root_view = new_view("root", id_counter);
        let mut root_container = dc_bundle::view::view_data::Container::new();
        root_container.children.push(parent_view);
        root_container.children.push(component_instance);
        root_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(root_container)),
            ..Default::default()
        })
        .into();

        let image_keys = collect_image_keys(&root_view, &doc);

        assert_eq!(image_keys.len(), 3);
        assert!(image_keys.contains("child_image"));
        assert!(image_keys.contains("main_component_image"));
        assert!(image_keys.contains("variant_image"));
    }

    #[test]
    fn test_no_images() {
        let doc = DesignComposeDefinition::new();
        let child_view = new_view("child", 1);
        let mut parent_view = new_view("parent", 0);
        let mut container = dc_bundle::view::view_data::Container::new();
        container.children.push(child_view);
        parent_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(container)),
            ..Default::default()
        })
        .into();

        let image_keys = collect_image_keys(&parent_view, &doc);
        assert!(image_keys.is_empty());
    }

    #[test]
    fn test_duplicate_images() {
        let doc = DesignComposeDefinition::new();
        let child_view1 = view_with_image("child1", "duplicate_image", 1);
        let child_view2 = view_with_image("child2", "duplicate_image", 2);
        let mut parent_view = new_view("parent", 0);
        let mut container = dc_bundle::view::view_data::Container::new();
        container.children.push(child_view1);
        container.children.push(child_view2);
        parent_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(container)),
            ..Default::default()
        })
        .into();

        let image_keys = collect_image_keys(&parent_view, &doc);
        assert_eq!(image_keys.len(), 1);
        assert!(image_keys.contains("duplicate_image"));
    }

    #[test]
    fn test_simple_hierarchy() {
        let doc = DesignComposeDefinition::new();
        let child_view = view_with_image("child", "child_image", 1);
        let mut parent_view = new_view("parent", 0);
        let mut container = dc_bundle::view::view_data::Container::new();
        container.children.push(child_view);
        parent_view.data = Some(ViewData {
            view_data_type: Some(View_data_type::Container(container)),
            ..Default::default()
        })
        .into();

        let image_keys = collect_image_keys(&parent_view, &doc);
        assert_eq!(image_keys.len(), 1);
        assert!(image_keys.contains("child_image"));
    }
}
