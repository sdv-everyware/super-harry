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

use display_list::DisplayListEntry;
use squoosh::drawable::bounds::Rect;

/// Helps resolving nodes for user inputs.
#[derive(Default, Debug)]
pub struct InteractionHelper {
    nodes: Vec<(String, Rect)>,
}

impl InteractionHelper {
    /// Creates a new instance.
    /// - `nodes`: The list of nodes and bounds we consider interactive.
    pub fn new(nodes: Vec<(String, Rect)>) -> Self {
        Self { nodes }
    }

    /// Creates a new `InteractionHelper` from the interactive nodes in a display list.
    pub fn from_display_list(dl: &[DisplayListEntry<'_>]) -> Self {
        InteractionHelper::new(
            dl.iter()
                .rev()
                .filter(|dl| dl.interactive && dl.name.is_some())
                // TODO: Consider moving away from bounds alone and do better hit testing that
                // also considers the view shape.
                // SAFETY: The preceding filter guarantees dl.name is Some.
                .map(|dl| {
                    (
                        dl.name
                            .as_ref()
                            .expect("Interactive node in display list must have a valid name")
                            .to_string(),
                        dl.absolute_bounds,
                    )
                })
                .collect(),
        )
    }

    /// Finds the node at the given position.
    /// - returns: The found node ids at the given location in propagation order.
    pub fn find_nodes_for_event(&self, x: u64, y: u64) -> Vec<String> {
        self.nodes
            .iter()
            .filter_map(|(node, rect)| {
                if rect.x <= x as f32
                    && rect.width + rect.x >= x as f32
                    && rect.y <= y as f32
                    && rect.y + rect.height >= y as f32
                {
                    Some(node.clone())
                } else {
                    None
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use display_list::{DisplayListAppearance, DisplayListEntry};

    #[test]
    fn test_find_nodes_for_event_single_node() {
        let nodes =
            vec![("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 })];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(50, 50);
        assert_eq!(found_nodes, vec!["node1".to_string()]);
    }

    #[test]
    fn test_find_nodes_for_event_multiple_nodes() {
        let nodes = vec![
            ("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 }),
            ("node2".to_string(), Rect { x: 50.0, y: 50.0, width: 100.0, height: 100.0 }),
        ];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(75, 75);
        assert_eq!(found_nodes, vec!["node1".to_string(), "node2".to_string()]);
    }

    #[test]
    fn test_find_nodes_for_event_no_nodes() {
        let nodes =
            vec![("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 })];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(200, 200);
        assert!(found_nodes.is_empty());
    }

    #[test]
    fn test_find_nodes_for_event_on_border() {
        let nodes =
            vec![("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 })];
        let interaction_helper = InteractionHelper::new(nodes);

        // Top-left corner
        let found_nodes = interaction_helper.find_nodes_for_event(10, 10);
        assert_eq!(found_nodes, vec!["node1".to_string()]);

        // Bottom-right corner
        let found_nodes = interaction_helper.find_nodes_for_event(110, 110);
        assert_eq!(found_nodes, vec!["node1".to_string()]);
    }

    #[test]
    fn test_find_nodes_for_event_empty_nodes() {
        let nodes = vec![];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(50, 50);
        assert!(found_nodes.is_empty());
    }

    #[test]
    fn test_from_display_list() {
        let appearance = DisplayListAppearance::Rect {
            rect: Rect::new(0f32, 0f32, 1f32, 2f32),
            style: Default::default(),
        };
        let dl = vec![
            DisplayListEntry {
                name: Some("node1".into()),
                bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                absolute_bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                interactive: true,
                appearance: appearance.clone(),
            },
            DisplayListEntry {
                name: Some("node2".into()),
                bounds: Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 },
                absolute_bounds: Rect { x: 0.0, y: 0.0, width: 10.0, height: 10.0 },
                interactive: false,
                appearance: appearance.clone(),
            },
            DisplayListEntry {
                name: Some("node3".into()),
                bounds: Rect { x: 50.0, y: 50.0, width: 100.0, height: 100.0 },
                absolute_bounds: Rect { x: 50.0, y: 50.0, width: 100.0, height: 100.0 },
                interactive: true,
                appearance: appearance.clone(),
            },
        ];

        let interaction_helper = InteractionHelper::from_display_list(&dl);
        let found_nodes = interaction_helper.find_nodes_for_event(75, 75);
        // The order is reversed from the display list because we iterate it backwards.
        assert_eq!(found_nodes, vec!["node3".to_string(), "node1".to_string()]);
    }

    #[test]
    fn test_from_display_list_reverse_order() {
        let appearance = DisplayListAppearance::Rect {
            rect: Rect::new(0f32, 0f32, 1f32, 2f32),
            style: Default::default(),
        };
        let dl = vec![
            DisplayListEntry {
                name: Some("node1".into()),
                bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                absolute_bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                interactive: true,
                appearance: appearance.clone(),
            },
            DisplayListEntry {
                name: Some("node2".into()),
                bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                absolute_bounds: Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 },
                interactive: true,
                appearance: appearance.clone(),
            },
        ];

        let interaction_helper = InteractionHelper::from_display_list(&dl);
        let found_nodes = interaction_helper.find_nodes_for_event(50, 50);
        assert_eq!(found_nodes, vec!["node2".to_string(), "node1".to_string()]);
    }

    #[test]
    fn test_find_nodes_for_event_partial_overlap() {
        let nodes = vec![
            ("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 100.0, height: 100.0 }),
            ("node2".to_string(), Rect { x: 120.0, y: 120.0, width: 100.0, height: 100.0 }),
        ];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(50, 50);
        assert_eq!(found_nodes, vec!["node1".to_string()]);
    }

    #[test]
    fn test_find_nodes_for_event_zero_size_rect() {
        let nodes = vec![
            ("node1".to_string(), Rect { x: 10.0, y: 10.0, width: 0.0, height: 0.0 }),
            ("node2".to_string(), Rect { x: 20.0, y: 20.0, width: 10.0, height: 10.0 }),
        ];
        let interaction_helper = InteractionHelper::new(nodes);

        let found_nodes = interaction_helper.find_nodes_for_event(10, 10);
        assert_eq!(found_nodes, vec!["node1".to_string()]);

        let found_nodes = interaction_helper.find_nodes_for_event(25, 25);
        assert_eq!(found_nodes, vec!["node2".to_string()]);
    }
}
