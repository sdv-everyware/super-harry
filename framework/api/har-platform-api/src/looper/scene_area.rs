/*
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

//! Which external scene a touch goes to.

use std::collections::HashMap;

/// Where the last display list of a display draws an external image: the area in which a
/// touch can start a sequence for its scene. In the display list's coordinates (layout units),
/// as the hit test of the interactive nodes (`InteractionHelper`): a transform drawn on a node
/// (a press scale, a transform animation) is in neither.
#[derive(Clone, Debug, PartialEq)]
pub struct SceneArea {
    /// The external image's tag, the scene's.
    pub tag: String,
    /// Left edge.
    pub x: f32,
    /// Top edge.
    pub y: f32,
    /// Width.
    pub width: f32,
    /// Height.
    pub height: f32,
    /// The image's place in the display list: what comes later is drawn over it.
    pub paint_order: usize,
}

impl SceneArea {
    /// True when the point is inside the area.
    pub fn contains(&self, x: f32, y: f32) -> bool {
        x >= self.x && x < self.x + self.width && y >= self.y && y < self.y + self.height
    }
}

/// The area whose scene a touch that starts at (`x`, `y`) goes to: the topmost area there,
/// unless an interactive node drawn over it is there too (a button over the scene keeps its
/// taps; the tile under it, which holds the scene, does not). `nodes_at_point` are the
/// interactive nodes at the point, `interactive_paint_order` the place of each interactive node
/// in the display list. `areas` are in paint order.
pub fn scene_area_for_touch<'a>(
    areas: &'a [SceneArea],
    interactive_paint_order: &HashMap<String, usize>,
    nodes_at_point: &[String],
    x: f32,
    y: f32,
) -> Option<&'a SceneArea> {
    let area = areas.iter().rev().find(|a| a.contains(x, y))?;
    let over_scene = nodes_at_point
        .iter()
        .filter_map(|node| interactive_paint_order.get(node))
        .any(|&paint_order| paint_order > area.paint_order);
    (!over_scene).then_some(area)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn area(tag: &str, x: f32, paint_order: usize) -> SceneArea {
        SceneArea { tag: tag.into(), x, y: 0.0, width: 100.0, height: 100.0, paint_order }
    }

    fn order(nodes: &[(&str, usize)]) -> HashMap<String, usize> {
        nodes.iter().map(|(n, p)| (n.to_string(), *p)).collect()
    }

    #[test]
    fn a_touch_on_a_scene_goes_to_it() {
        let areas = [area("#zone/a", 0.0, 5)];
        let found = scene_area_for_touch(&areas, &HashMap::new(), &[], 50.0, 50.0);
        assert_eq!(found.map(|a| a.tag.as_str()), Some("#zone/a"));
        assert!(scene_area_for_touch(&areas, &HashMap::new(), &[], 150.0, 50.0).is_none());
    }

    #[test]
    fn the_tile_under_the_scene_does_not_keep_the_touch() {
        let areas = [area("#zone/a", 0.0, 5)];
        let tile = order(&[("Tile", 3)]);
        let found = scene_area_for_touch(&areas, &tile, &["Tile".into()], 50.0, 50.0);
        assert_eq!(found.map(|a| a.tag.as_str()), Some("#zone/a"));
    }

    #[test]
    fn a_button_over_the_scene_keeps_its_taps() {
        let areas = [area("#zone/a", 0.0, 5)];
        let button = order(&[("Tile", 3), ("Close", 8)]);
        let at = ["Tile".to_string(), "Close".to_string()];
        assert!(scene_area_for_touch(&areas, &button, &at, 50.0, 50.0).is_none());
    }

    #[test]
    fn of_two_scenes_the_one_drawn_on_top_gets_the_touch() {
        let areas = [area("#zone/under", 0.0, 2), area("#zone/over", 50.0, 6)];
        let found = scene_area_for_touch(&areas, &HashMap::new(), &[], 75.0, 50.0);
        assert_eq!(found.map(|a| a.tag.as_str()), Some("#zone/over"));
        // a node between the two keeps the touch from the lower one only
        let between = order(&[("Card", 4)]);
        let at = ["Card".to_string()];
        let found = scene_area_for_touch(&areas, &between, &at, 75.0, 50.0);
        assert_eq!(found.map(|a| a.tag.as_str()), Some("#zone/over"));
        assert!(scene_area_for_touch(&areas, &between, &at, 25.0, 50.0).is_none());
    }
}
