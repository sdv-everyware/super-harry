/*
 * Copyright (C) 2026 The Android Open Source Project
 */

//! A Figma document fetcher application for Harry.
//! This tool fetches Figma documents using the design-compose definition, resolves document IDs,
//! and validates that all required nodes and component variants are present in the document.

use clap::Parser;
use customizations::DesignDocumentMetadata;
use customizations::GetExpectedVariants;
use dc_bundle::definition::NodeQuery;
use dc_bundle::definition_file::load_design_def;
use dc_figma_import::tools::fetch::fetch;
use harry_app_core::configuration::HarryAppOptionsJson;
use harry_app_core::ui::model::UiModel;
use serde::Deserialize;
use std::collections::HashSet;
use std::fs;
use std::path::PathBuf;

#[derive(Parser, Debug)]
struct FetchArgs {
    /// Path to JSON config file (e.g. harry-config.json).
    #[arg(short = 'c', long = "config")]
    config_file_path: Option<String>,

    /// The document ID to fetch.
    #[arg(short = 'd', long = "doc-id")]
    document_id: Option<String>,

    /// Folder or file path where the document should be saved.
    #[arg(short = 'o', long = "output")]
    output_path: Option<String>,

    /// Path to the figma-document-ids.json.
    #[arg(short = 'i', long = "ids-json", default_value = "scripts/figma-document-ids.json")]
    ids_json_path: String,

    /// Figma API Key (access token).
    #[arg(short = 'k', long = "api-key")]
    api_key: Option<String>,

    /// Run in offline mode without downloading the Figma document.
    #[arg(long)]
    offline: bool,
}

#[derive(Deserialize, Debug)]
struct FigmaDocIdEntry {
    name: String,
    doc_id: String,
}

#[derive(Deserialize, Debug)]
struct FigmaDocumentIdsJson {
    figma_docs: Vec<FigmaDocIdEntry>,
}

// Helper to recursively traverse views and variants in the downloaded document
// to collect all reachable nodes and components
fn collect_reachable_nodes(
    doc: &dc_bundle::design_compose_definition::DesignComposeDefinition,
    view: &dc_bundle::view::View,
    nodes_found: &mut std::collections::HashSet<String>,
    visited: &mut std::collections::HashSet<u32>,
) {
    use dc_bundle::definition::NodeQuery;
    // Prevent infinite recursion
    if !visited.insert(view.unique_id) {
        return;
    }

    if !view.name.is_empty() {
        nodes_found.insert(view.name.clone());
    }
    if !view.id.is_empty() {
        nodes_found.insert(view.id.clone());
    }

    // Handle component instances and their variants
    if let Some(component_info) = view.component_info.as_ref() {
        if !component_info.component_set_name.is_empty() {
            nodes_found.insert(component_info.component_set_name.clone());
            let component_set_query = NodeQuery::component_set(&component_info.component_set_name);
            let component_set = doc.views.get(&component_set_query.encode()).or_else(|| {
                doc.views.get(&NodeQuery::name(&component_info.component_set_name).encode())
            });

            if let Some(component_set_view) = component_set {
                collect_reachable_nodes(doc, component_set_view, nodes_found, visited);
            }
        }
    }

    // Recursively traverse children
    if let Some(view_data) = view.data.as_ref() {
        if let Some(dc_bundle::view::view_data::View_data_type::Container(container)) =
            &view_data.view_data_type
        {
            for child in &container.children {
                collect_reachable_nodes(doc, child, nodes_found, visited);
            }
        }
    }
}

fn main() {
    har_log::init_logger("harry-figma-fetcher");
    let args = FetchArgs::parse();

    let mut api_key = args.api_key;
    if api_key.is_none() {
        api_key = std::env::var("FIGMA_ACCESS_TOKEN").ok();
    }

    let mut root_node_ids = std::collections::HashSet::new();

    let mut targets = Vec::new();
    let mut fetch_nodes = std::collections::HashSet::new();

    // Read IDs json file ALWAYS
    let ids_file_str =
        fs::read_to_string(&args.ids_json_path).expect("Failed to read figma document IDs file");
    let ids_json: FigmaDocumentIdsJson =
        serde_json::from_str(&ids_file_str).expect("Failed to parse figma document IDs file");

    // Step 1: Populate nodes from config if passed
    if let Some(config_path) = &args.config_file_path {
        let file = fs::File::open(config_path).expect("Failed to open config file");
        let json: HarryAppOptionsJson = serde_json::from_reader(std::io::BufReader::new(file))
            .expect("Failed to parse config file");

        let doc_name = json.document_id;
        ids_json
            .figma_docs
            .iter()
            .find(|entry| entry.name == doc_name)
            .expect("Could not find the document name in figma document IDs file");

        for display in &json.displays {
            if let Some(root_node_id) = &display.root_node_id {
                root_node_ids.insert(root_node_id.clone());
                fetch_nodes.insert(root_node_id.clone());
            }
        }
        // Add UiModel metadata nodes
        for entry in &UiModel::metadata() {
            fetch_nodes.insert(entry.node_id.to_string());
        }
    }

    // Step 2: Determine targets
    if let Some(doc_id) = args.document_id {
        // Case 3: Document ID passed in
        // Try to find name in IDs JSON to resolve path
        let resolved_doc = ids_json.figma_docs.iter().find(|entry| entry.doc_id == doc_id);

        let output_path = if let Some(entry) = resolved_doc {
            PathBuf::from(format!("service/harry-prebuilt/data/assets/common/figma/{}", entry.name))
        } else if let Some(path) = args.output_path.clone() {
            PathBuf::from(path)
        } else {
            panic!("No output file was specified for document ID {} and it was not found in figma-document-ids.json", doc_id);
        };

        // Use fetch_nodes if populated (from config), otherwise empty list
        let nodes =
            if fetch_nodes.is_empty() { vec![] } else { fetch_nodes.iter().cloned().collect() };

        targets.push((doc_id, output_path, nodes));
    } else if let Some(config_path) = &args.config_file_path {
        // Case 1: Only config passed in (we already read it in Step 1!)
        let file = fs::File::open(config_path).expect("Failed to open config file");
        let json: HarryAppOptionsJson = serde_json::from_reader(std::io::BufReader::new(file))
            .expect("Failed to parse config file");

        let doc_name = json.document_id;
        let resolved_doc = ids_json
            .figma_docs
            .iter()
            .find(|entry| entry.name == doc_name)
            .expect("Could not find the document name in figma document IDs file");

        let output_path =
            PathBuf::from(format!("service/harry-prebuilt/data/assets/common/figma/{}", doc_name));

        // Discover referenced components from existing doc if it exists
        let mut current_fetch_nodes = fetch_nodes.clone();
        if output_path.exists() {
            if let Ok((_, doc)) = load_design_def(&output_path) {
                for view in doc.views.values() {
                    if let Some(comp_info) = view.component_info.as_ref() {
                        let comp_name = &comp_info.component_set_name;
                        if !comp_name.is_empty() {
                            current_fetch_nodes.insert(comp_name.clone());
                        }
                    }
                }
            }
        }

        targets.push((
            resolved_doc.doc_id.clone(),
            output_path,
            current_fetch_nodes.into_iter().collect(),
        ));

        // Splash doc
        if let Some(splash_doc_name) = json.splash_document_id {
            let resolved_splash = ids_json
                .figma_docs
                .iter()
                .find(|entry| entry.name == splash_doc_name)
                .expect("Could not find the splash document name in figma document IDs file");

            let splash_output_path = PathBuf::from(format!(
                "service/harry-prebuilt/data/assets/common/figma/{}",
                splash_doc_name
            ));
            // Use fetch_nodes for splash doc too if requested by user
            targets.push((
                resolved_splash.doc_id.clone(),
                splash_output_path,
                fetch_nodes.iter().cloned().collect(),
            ));
        }
    } else {
        // Case 2: Update all mentioned docs
        for entry in &ids_json.figma_docs {
            let output_path = PathBuf::from(format!(
                "service/harry-prebuilt/data/assets/common/figma/{}",
                entry.name
            ));
            targets.push((entry.doc_id.clone(), output_path, vec![]));
        }
    }

    // Now perform fetching for all targets!
    for (doc_id, output_path, nodes) in targets {
        if args.offline {
            log::info!(
                "Skipping Figma document download for {} (offline mode enabled). Target path: {}. Nodes to fetch: {}",
                doc_id,
                output_path.display(),
                nodes.len()
            );
            for node in &nodes {
                log::info!("  - {}", node);
            }
        }

        if !args.offline {
            log::info!(
                "Fetching Figma document '{}' to '{}' with {} nodes...",
                doc_id,
                output_path.display(),
                nodes.len()
            );
            for node in &nodes {
                log::info!("  - {}", node);
            }

            let fetch_args = dc_figma_import::tools::fetch::Args {
                doc_id: doc_id.clone(),
                api_key: Some(api_key.clone().expect("Figma API key / access token not provided, please use --api-key or set FIGMA_ACCESS_TOKEN environment variable")),
                nodes,
                output: output_path.clone(),
                http_proxy: None,
                scalableui: false,
                version_id: None,
            };

            if let Err(e) = fetch(fetch_args) {
                log::error!("Fetch failed for {}: {:?}", doc_id, e);
                std::process::exit(1);
            }
        }

        // Load the serialized doc using dc_bundle and print warnings for missing nodes.
        let (_, doc) = match load_design_def(&output_path) {
            Ok(d) => d,
            Err(e) => {
                log::error!("Failed to load document {}: {:?}", output_path.display(), e);
                std::process::exit(1);
            }
        };

        let mut nodes_found = HashSet::new();
        let mut visited = HashSet::new();
        for view in doc.views.values() {
            collect_reachable_nodes(&doc, view, &mut nodes_found, &mut visited);
        }

        let mut missing = false;
        let metadata = UiModel::metadata();
        let expected_variant_sets = UiModel::get_expected_variants();

        for entry in &metadata {
            let found = nodes_found.contains(entry.node_id);
            if !found {
                if root_node_ids.contains(entry.node_id) {
                    log::error!("Error: required root node/component '{}' is missing in the downloaded document!", entry.node_id);
                } else {
                    log::warn!(
                        "Warning: required node/component '{}' is missing in the downloaded document!",
                        entry.node_id
                    );
                }
                missing = true;
                continue;
            }

            // Find the node in the doc to get its component name
            let query = NodeQuery::name(entry.node_id);
            if let Some(view) = doc.views.get(&query.encode()) {
                if let Some(comp_info) = view.component_info.as_ref() {
                    let comp_name = &comp_info.component_set_name;
                    if !comp_name.is_empty() {
                        // Find the component set view in the doc to check variants
                        let comp_set_query = NodeQuery::component_set(comp_name);
                        let comp_set_view = doc.views.get(&comp_set_query.encode());

                        if let Some(comp_set_view) = comp_set_view {
                            if let Some(view_data) = comp_set_view.data.as_ref() {
                                if let Some(
                                    dc_bundle::view::view_data::View_data_type::Container(
                                        container,
                                    ),
                                ) = &view_data.view_data_type
                                {
                                    let mut doc_variants = HashSet::new();
                                    for child in &container.children {
                                        if let Some(variant_info) = child.component_info.as_ref() {
                                            doc_variants.insert(variant_info.name.clone());
                                        }
                                    }

                                    // Check if this component matches ANY of the expected variant sets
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
                                        missing = true;
                                        let best_set = best_match_set
                                            .or_else(|| expected_variant_sets.first());

                                        if let Some(best_set) = best_set {
                                            let mut missing_variants = Vec::new();
                                            for v in best_set {
                                                if !doc_variants.contains(v.as_str()) {
                                                    missing_variants.push(v.clone());
                                                }
                                            }
                                            log::error!("Error: component '{}' (resolved from node '{}') is missing variants defined in model!", comp_name, entry.node_id);
                                            log::error!(
                                                "  Closest matching variant set requires: {:?}",
                                                best_set
                                            );
                                            log::error!(
                                                "  Missing variants: {:?}",
                                                missing_variants
                                            );
                                            log::error!(
                                                "  Found variants in doc: {:?}",
                                                doc_variants
                                            );
                                        } else {
                                            log::error!("Error: component '{}' (resolved from node '{}') does not match any expected variant sets!", comp_name, entry.node_id);
                                            log::error!(
                                                "  Found variants in doc: {:?}",
                                                doc_variants
                                            );
                                            log::error!(
                                                "  No expected variant sets defined in model."
                                            );
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if missing {
            log::info!("Finished fetching document {} with warnings/errors.", doc_id);
        } else {
            log::info!("Successfully fetched document {} without missing required nodes.", doc_id);
        }
    }
}
