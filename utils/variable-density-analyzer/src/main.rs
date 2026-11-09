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

use clap::Parser;
use dc_bundle::background::background::Background_type;
use dc_bundle::design_compose_definition::{
    DesignComposeDefinition, DesignComposeDefinitionHeader,
};
use dc_bundle::variable::color_or_var::ColorOrVarType;
use dc_bundle::variable::num_or_var::NumOrVarType;
use dc_bundle::view::view_data::View_data_type;
use dc_bundle::view::View;
use dc_bundle::view_shape::view_shape::Shape;
use protobuf::{CodedInputStream, Message};
use std::collections::HashMap;
use std::fs::File;
use std::path::PathBuf;

#[derive(Parser, Debug)]
#[command(author, version, about, long_about = None)]
struct Args {
    /// Path to the serialized DesignComposeDefinition file
    #[arg(short, long)]
    input: PathBuf,
}

#[derive(Clone, Copy, Debug)]
struct ViewStats {
    node_count: usize,
    var_count: usize,
}

fn main() {
    let args = Args::parse();

    let mut file = File::open(&args.input).expect("Failed to open input file");
    let mut buffer = Vec::new();
    use std::io::Read;
    file.read_to_end(&mut buffer).expect("Failed to read file");

    let mut cis = CodedInputStream::from_bytes(&buffer);

    // 1. Read Header Length
    let header_len = cis.read_raw_varint32().expect("Failed to read header length");
    let header_limit = cis.push_limit(header_len as u64).expect("Failed to push header limit");

    // 2. Parse Header
    let header = DesignComposeDefinitionHeader::parse_from(&mut cis)
        .expect("Failed to parse DesignComposeDefinitionHeader");
    cis.pop_limit(header_limit);
    println!("Header Version: {}", header.dc_version);

    // 3. Read Doc Length
    let dcd_length = cis.read_raw_varint32().expect("Failed to read doc length");
    let dcd_limit = cis.push_limit(dcd_length as u64).expect("Failed to push doc limit");

    // 4. Parse Doc
    let doc = DesignComposeDefinition::parse_from(&mut cis)
        .expect("Failed to parse DesignComposeDefinition");
    cis.pop_limit(dcd_limit);

    println!("Analyzed Document.");
    println!("Total Views Defined: {}", doc.views.len());

    // --- Analysis ---
    let mut cache: HashMap<String, ViewStats> = HashMap::new();
    let mut results: Vec<(String, ViewStats)> = Vec::new();

    for (key, _view) in &doc.views {
        let stats = analyze_subtree(key, &doc, &mut cache, 0);
        results.push((key.clone(), stats));
    }

    // Sort by Variable Count Descending
    results.sort_by(|a, b| b.1.var_count.cmp(&a.1.var_count));

    println!("--------------------------------------------------");
    println!("Deep Structure Analysis (Top 20 by Variable Count)");
    println!("--------------------------------------------------");
    println!(
        "{:<40} | {:<10} | {:<10} | {:<10}",
        "View Name (Encoded)", "Nodes", "Vars", "Density"
    );
    println!("{:-<40}-|-{:-<10}-|-{:-<10}-|-{:-<10}", "", "", "", "");

    for (key, stats) in results.iter().take(20) {
        // Try to get friendly name
        let view_name = if let Some(v) = doc.views.get(key) { v.name.clone() } else { key.clone() };
        let display_name =
            if view_name.len() > 37 { format!("{}...", &view_name[0..37]) } else { view_name };

        let density = if stats.node_count > 0 {
            (stats.var_count as f64 / stats.node_count as f64) * 100.0
        } else {
            0.0
        };

        println!(
            "{:<40} | {:<10} | {:<10} | {:<9.2}%",
            display_name, stats.node_count, stats.var_count, density
        );
    }
}

fn analyze_subtree(
    key: &str,
    doc: &DesignComposeDefinition,
    cache: &mut HashMap<String, ViewStats>,
    depth: usize,
) -> ViewStats {
    if depth > 50 {
        return ViewStats { node_count: 0, var_count: 0 };
    }
    if let Some(&stats) = cache.get(key) {
        return stats;
    }

    let Some(view) = doc.views.get(key) else {
        return ViewStats { node_count: 0, var_count: 0 };
    };

    let mut node_count = 1; // Self
    let mut var_count = count_vars_in_view(view);

    // Recurse children
    // Note: doc.views only stores Top Level definitions (Components, Roots).
    // Recursive children inside a View struct are NOT keys in doc.views! They
    // are nested in the struct.
    // However, `Instance` nodes refer to other keys.
    // I need to traverse `view.children`.

    // Actually, the `doc.views` map contains FLATTENED nodes if they are referenced components?
    // Or does it contain the full tree?
    // In `PreRenderer`, we clone trees.
    // `collect_deps` recurses into children.

    // Let's recurse into children available in the struct first.
    if let Some(view_data) = view.data.as_ref() {
        if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
            for child in &container.children {
                // Child is a View struct.
                // If it's a simple node, we count it.
                // If it's an INSTANCE (does View have an instance_id?), we might jump?
                // `View` struct does not seem to have explicit "Instance" pointer in this version,
                // unless `component_info` implies it?
                // Usually DC inlines everything EXCEPT when using overrides/variants.

                // For this analysis, we'll treat the inlined tree as the subtree.
                // We just recurse on the child *struct*.
                let child_stats = analyze_view_struct(child, doc, cache, depth + 1);
                node_count += child_stats.node_count;
                var_count += child_stats.var_count;
            }
        }
    }

    let stats = ViewStats { node_count, var_count };
    cache.insert(key.to_string(), stats);
    stats
}

// Helper to analyze a View struct (which might not be in the map)
fn analyze_view_struct(
    view: &View,
    doc: &DesignComposeDefinition,
    cache: &mut HashMap<String, ViewStats>,
    depth: usize,
) -> ViewStats {
    let mut node_count = 1;
    let mut var_count = count_vars_in_view(view);

    if let Some(view_data) = view.data.as_ref() {
        if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
            for child in &container.children {
                let child_stats = analyze_view_struct(child, doc, cache, depth + 1);
                node_count += child_stats.node_count;
                var_count += child_stats.var_count;
            }
        }
    }
    ViewStats { node_count, var_count }
}

fn count_vars_in_view(view: &View) -> usize {
    let mut count = 0;

    if let Some(style) = view.style.as_ref().and_then(|s| s.node_style.as_ref()) {
        // Font Size
        if let Some(NumOrVarType::Var(_)) =
            style.font_size.as_ref().and_then(|n| n.NumOrVarType.as_ref())
        {
            count += 1;
        }
        // Font Weight
        if let Some(NumOrVarType::Var(_)) = style
            .font_weight
            .as_ref()
            .and_then(|w| w.weight.as_ref())
            .and_then(|n| n.NumOrVarType.as_ref())
        {
            count += 1;
        }

        // Font Color
        if let Some(bg) = style.font_color.as_ref() {
            count += count_vars_in_background(bg);
        }

        // Backgrounds
        for bg in &style.backgrounds {
            count += count_vars_in_background(bg);
        }

        // Stroke
        if let Some(stroke) = style.stroke.as_ref() {
            for s in &stroke.strokes {
                count += count_vars_in_background(s);
            }
        }
    }

    // Shape Data
    if let Some(view_data) = view.data.as_ref() {
        if let Some(View_data_type::Container(container)) = &view_data.view_data_type {
            if let Some(shape) = container.shape.as_ref().and_then(|s| s.shape.as_ref()) {
                match shape {
                    Shape::RoundRect(r) => {
                        for radius in &r.corner_radii {
                            if let Some(NumOrVarType::Var(_)) = radius.NumOrVarType.as_ref() {
                                count += 1;
                            }
                        }
                    }
                    Shape::VectorRect(r) => {
                        for radius in &r.corner_radii {
                            if let Some(NumOrVarType::Var(_)) = radius.NumOrVarType.as_ref() {
                                count += 1;
                            }
                        }
                    }
                    _ => {}
                }
            }
        }
    }

    count
}

fn count_vars_in_background(bg: &dc_bundle::background::Background) -> usize {
    let mut count = 0;
    match bg.background_type.as_ref() {
        Some(Background_type::Solid(color)) => {
            if let Some(ColorOrVarType::Var(_)) = color.ColorOrVarType.as_ref() {
                count += 1;
            }
        }
        Some(Background_type::LinearGradient(grad)) => {
            for stop in &grad.color_stops {
                if let Some(color) = stop.color.as_ref() {
                    if let Some(ColorOrVarType::Var(_)) = color.ColorOrVarType.as_ref() {
                        count += 1;
                    }
                }
            }
        }
        Some(Background_type::AngularGradient(grad)) => {
            for stop in &grad.color_stops {
                if let Some(color) = stop.color.as_ref() {
                    if let Some(ColorOrVarType::Var(_)) = color.ColorOrVarType.as_ref() {
                        count += 1;
                    }
                }
            }
        }
        Some(Background_type::RadialGradient(grad)) => {
            for stop in &grad.color_stops {
                if let Some(color) = stop.color.as_ref() {
                    if let Some(ColorOrVarType::Var(_)) = color.ColorOrVarType.as_ref() {
                        count += 1;
                    }
                }
            }
        }
        _ => {}
    }
    count
}
