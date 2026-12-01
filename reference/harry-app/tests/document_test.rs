/*
 * Copyright (C) 2026 The Android Open Source Project
 */

use harry::state::FigmaDocumentLoader;
use harry_app_core::configuration;
use harry_app_utils::document_loader::LocalDiskFigmaLoader;
use std::collections::HashSet;

fn get_test_path(relative_path: &str) -> String {
    if let Ok(top) = std::env::var("ANDROID_BUILD_TOP") {
        return format!("{}/packages/services/display_safety/{}", top, relative_path);
    }

    if std::path::Path::new(relative_path).exists() {
        return relative_path.to_string();
    }
    let fallback = format!("../../{}", relative_path);
    if std::path::Path::new(&fallback).exists() {
        return fallback;
    }

    let stripped_path = relative_path
        .replace("service/harry-prebuilt/data/assets/", "")
        .replace("service/harry-prebuilt/data/assets", ".");
    if stripped_path == "." {
        if std::path::Path::new("./sdv").exists() {
            return stripped_path;
        }
    } else if std::path::Path::new(&stripped_path).exists() {
        return stripped_path;
    }
    fallback
}

fn load_test_doc(
) -> (configuration::HarryAppOptions, dc_bundle::design_compose_definition::DesignComposeDefinition)
{
    let config_path = get_test_path(
        "service/harry-prebuilt/data/assets/sdv/config/cluster_display/harry-config.json",
    );
    let resource_path = get_test_path("service/harry-prebuilt/data/assets");
    let documents_path = get_test_path("service/harry-prebuilt/data/assets/common/figma");

    let options = configuration::find_configuration(&config_path, Some(&resource_path))
        .expect("Failed to load default configuration for testing");

    let document_loader = LocalDiskFigmaLoader::new(documents_path);
    let (_, doc) = document_loader
        .load_document(&options.document_id)
        .expect("Failed to load Figma document for testing");

    (options, doc)
}

fn extract_variants_from_source(content: &str, all_sets: &mut Vec<Vec<String>>) {
    let lines: Vec<&str> = content.lines().collect();
    let mut i = 0;
    while i < lines.len() {
        let line = lines[i].trim();
        if line.contains("#[derive") && line.contains("IntoVariantCustomizer") {
            while i < lines.len() && !lines[i].contains("pub enum") && !lines[i].contains("enum ") {
                i += 1;
            }
            if i < lines.len() {
                let mut variants = Vec::new();
                i += 1;
                while i < lines.len() && !lines[i].contains("}") {
                    let l = lines[i].trim();
                    if l.contains("#[DesignVariant(variant =") {
                        if let Some(start) = l.find("\"") {
                            if let Some(end) = l.rfind("\"") {
                                if start < end {
                                    let variant = &l[start + 1..end];
                                    variants.push(variant.to_string());
                                }
                            }
                        }
                    }
                    i += 1;
                }
                if !variants.is_empty() {
                    all_sets.push(variants);
                }
            }
        }
        i += 1;
    }
}

#[test]
fn test_required_root_nodes() {
    let (options, doc) = load_test_doc();

    use dc_bundle::definition::NodeQuery;

    for display in &options.displays {
        if let Some(root_node_id) = &display.root_node_id {
            let key = NodeQuery::name(root_node_id).encode();
            assert!(
                doc.views.contains_key(&key),
                "Expected root node ID '{}' from config was not found in downloaded Figma document!",
                root_node_id
            );
        }
    }
}

#[test]
fn test_component_variants() {
    let (_, doc) = load_test_doc();

    use dc_bundle::definition::NodeQuery;

    fn verify_component_variants(
        doc: &dc_bundle::design_compose_definition::DesignComposeDefinition,
        view: &dc_bundle::view::View,
        visited: &mut HashSet<u32>,
    ) {
        if !visited.insert(view.unique_id) {
            return;
        }

        if let Some(component_info) = view.component_info.as_ref() {
            if !component_info.component_set_name.is_empty() {
                let component_set_query =
                    NodeQuery::component_set(&component_info.component_set_name);
                if let Some(component_set) = doc.views.get(&component_set_query.encode()) {
                    if let Some(view_data) = component_set.data.as_ref() {
                        if let Some(dc_bundle::view::view_data::View_data_type::Container(
                            container,
                        )) = &view_data.view_data_type
                        {
                            for variant_view in &container.children {
                                if let Some(variant_info) = variant_view.component_info.as_ref() {
                                    let variant_query = NodeQuery::variant(
                                        variant_info.name.clone(),
                                        variant_info.component_set_name.clone(),
                                    );
                                    assert!(
                                        doc.views.contains_key(&variant_query.encode()),
                                        "Expected variant view for variant '{}' in component set '{}' was not found in downloaded Figma document!",
                                        variant_info.name,
                                        variant_info.component_set_name
                                    );
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(view_data) = view.data.as_ref() {
            if let Some(dc_bundle::view::view_data::View_data_type::Container(container)) =
                &view_data.view_data_type
            {
                for child in &container.children {
                    verify_component_variants(doc, child, visited);
                }
            }
        }
    }

    let mut visited = HashSet::new();
    for view in doc.views.values() {
        verify_component_variants(&doc, view, &mut visited);
    }
}

#[test]
fn test_node_ids() {
    let (_, doc) = load_test_doc();

    use customizations::DesignDocumentMetadata;
    use dc_bundle::definition::NodeQuery;
    use harry_app_core::ui::model::UiModel;

    fn collect_reachable_nodes(
        doc: &dc_bundle::design_compose_definition::DesignComposeDefinition,
        view: &dc_bundle::view::View,
        nodes_found: &mut HashSet<String>,
        visited: &mut HashSet<u32>,
        path: Vec<String>,
    ) {
        if !visited.insert(view.unique_id) {
            return;
        }

        let mut current_path = path;
        let mut name_added = false;
        if !view.name.is_empty() {
            current_path.push(view.name.clone());
            name_added = true;
            if view.name == "#buggy" {
                println!("FOUND_BUGGY_PATH_NAME: {}", current_path.join(" -> "));
            }
            nodes_found.insert(view.name.clone());
        }
        if !view.id.is_empty() {
            if !name_added {
                current_path.push(view.id.clone());
            }
            if view.id == "#buggy" {
                println!("FOUND_BUGGY_PATH_ID: {}", current_path.join(" -> "));
            }
            nodes_found.insert(view.id.clone());
        }

        if let Some(component_info) = view.component_info.as_ref() {
            if !component_info.component_set_name.is_empty() {
                let component_set_query =
                    NodeQuery::component_set(&component_info.component_set_name);
                let component_set = doc.views.get(&component_set_query.encode()).or_else(|| {
                    doc.views.get(&NodeQuery::name(&component_info.component_set_name).encode())
                });

                if let Some(component_set_view) = component_set {
                    if let Some(view_data) = component_set_view.data.as_ref() {
                        if let Some(dc_bundle::view::view_data::View_data_type::Container(
                            container,
                        )) = &view_data.view_data_type
                        {
                            for variant_view in &container.children {
                                if let Some(variant_info) = variant_view.component_info.as_ref() {
                                    let variant_query = NodeQuery::variant(
                                        variant_info.name.clone(),
                                        variant_info.component_set_name.clone(),
                                    );
                                    if let Some(variant_view_from_doc) =
                                        doc.views.get(&variant_query.encode())
                                    {
                                        collect_reachable_nodes(
                                            doc,
                                            variant_view_from_doc,
                                            nodes_found,
                                            visited,
                                            current_path.clone(),
                                        );
                                    } else {
                                        collect_reachable_nodes(
                                            doc,
                                            variant_view,
                                            nodes_found,
                                            visited,
                                            current_path.clone(),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(view_data) = view.data.as_ref() {
            if let Some(dc_bundle::view::view_data::View_data_type::Container(container)) =
                &view_data.view_data_type
            {
                for child in &container.children {
                    collect_reachable_nodes(doc, child, nodes_found, visited, current_path.clone());
                }
            }
        }
    }

    let mut nodes_found = HashSet::new();
    let mut visited = HashSet::new();
    for view in doc.views.values() {
        collect_reachable_nodes(&doc, view, &mut nodes_found, &mut visited, Vec::new());
    }

    har_log::init_logger("document_test");

    let mut expected_variant_sets = Vec::new();
    let model_path = "../harry-app-core/src/ui/model.rs";
    if let Ok(content) = std::fs::read_to_string(model_path) {
        extract_variants_from_source(&content, &mut expected_variant_sets);
    } else {
        log::warn!(
            "Warning: Failed to read model.rs at {}. Expected variant sets might be incomplete.",
            model_path
        );
    }

    let metadata = UiModel::metadata();
    for item in metadata {
        let found = nodes_found.contains(item.node_id);
        if !found {
            log::warn!(
                "Warning: node ID '{}' specified in UiModel was not found in the document node tree!",
                item.node_id
            );
            continue;
        }

        // Check variants if it's a component
        let query = NodeQuery::name(item.node_id);
        if let Some(view) = doc.views.get(&query.encode()) {
            if let Some(comp_info) = view.component_info.as_ref() {
                let comp_name = &comp_info.component_set_name;
                if !comp_name.is_empty() {
                    let comp_set_query = NodeQuery::component_set(comp_name);
                    if let Some(comp_set_view) = doc.views.get(&comp_set_query.encode()) {
                        if let Some(view_data) = comp_set_view.data.as_ref() {
                            if let Some(dc_bundle::view::view_data::View_data_type::Container(
                                container,
                            )) = &view_data.view_data_type
                            {
                                let mut doc_variants = HashSet::new();
                                for child in &container.children {
                                    if let Some(variant_info) = child.component_info.as_ref() {
                                        doc_variants.insert(variant_info.name.clone());
                                    }
                                }

                                let mut matched = false;
                                let mut best_match_set = None;
                                let mut max_overlap = 0;

                                for expected_set in &expected_variant_sets {
                                    let mut all_present = true;
                                    let mut overlap = 0;
                                    for v in expected_set {
                                        if doc_variants.contains(v) {
                                            overlap += 1;
                                        } else {
                                            all_present = false;
                                        }
                                    }
                                    if all_present {
                                        matched = true;
                                        break;
                                    }
                                    if overlap > max_overlap {
                                        max_overlap = overlap;
                                        best_match_set = Some(expected_set);
                                    }
                                }

                                if !matched {
                                    if let Some(best_set) = best_match_set {
                                        let mut missing_variants = Vec::new();
                                        for v in best_set {
                                            if !doc_variants.contains(v) {
                                                missing_variants.push(v.clone());
                                            }
                                        }
                                        log::warn!("Warning: component '{}' (resolved from node '{}') is missing variants defined in model!", comp_name, item.node_id);
                                        log::warn!(
                                            "  Closest matching variant set requires: {:?}",
                                            best_set
                                        );
                                        log::warn!("  Missing variants: {:?}", missing_variants);
                                        log::warn!("  Found variants in doc: {:?}", doc_variants);
                                    } else {
                                        log::warn!("Warning: component '{}' (resolved from node '{}') does not match any expected variant sets!", comp_name, item.node_id);
                                        log::warn!("  Found variants in doc: {:?}", doc_variants);
                                        log::warn!("  Expected variant sets defined in model:");
                                        for set in &expected_variant_sets {
                                            log::warn!("    {:?}", set);
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }
    }
}
