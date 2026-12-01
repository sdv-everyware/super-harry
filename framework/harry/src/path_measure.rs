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

use har_graphics_types::{PathCommand, PathElement, WindingRule};
use squoosh::drawable::bounds::Point;

// Tolerance for adaptive subdivision. A smaller value means more subdivisions
// and greater accuracy.
const SUBDIVISION_TOLERANCE: f32 = 0.1;

/// A pre-calculated segment of a path, storing its type, points, and length.
#[derive(Debug, Clone, PartialEq)]
struct PathSegment {
    command: PathCommand,
    start_point: Point,
    length: f32,
}

/// A helper struct for measuring and truncating vector paths.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct PathMeasure {
    segments: Vec<PathSegment>,
    total_length: f32,
    winding_rule: WindingRule,
}

impl PathMeasure {
    /// Creates a new `PathMeasure` and pre-calculates path segment lengths.
    pub(crate) fn new(path: &[PathElement]) -> Self {
        let mut segments = Vec::new();
        let mut total_length = 0.0;
        let mut current_pos = Point::zero();
        let mut subpath_start = Point::zero();

        for path_element in path {
            for command in &path_element.commands {
                let start_point = current_pos;
                let segment_length = match *command {
                    PathCommand::MoveTo { x, y } => {
                        current_pos = Point { x, y };
                        subpath_start = current_pos;
                        0.0
                    }
                    PathCommand::LineTo { x, y } => {
                        let end_pos = Point { x, y };
                        let length = (end_pos - current_pos).length();
                        current_pos = end_pos;
                        length
                    }
                    PathCommand::QuadTo { px, py, x, y } => {
                        let p0 = current_pos;
                        let p1 = Point { x: px, y: py };
                        let p2 = Point { x, y };
                        let length = Self::quad_bezier_length(p0, p1, p2);
                        current_pos = p2;
                        length
                    }
                    PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                        let p0 = current_pos;
                        let p1 = Point { x: p1_x, y: p1_y };
                        let p2 = Point { x: p2_x, y: p2_y };
                        let p3 = Point { x, y };
                        let length = Self::cubic_bezier_length(p0, p1, p2, p3);
                        current_pos = p3;
                        length
                    }
                    PathCommand::Close => {
                        let length = (subpath_start - current_pos).length();
                        current_pos = subpath_start;
                        length
                    }
                };

                segments.push(PathSegment {
                    command: command.clone(),
                    start_point,
                    length: segment_length,
                });
                total_length += segment_length;
            }
        }

        Self {
            segments,
            total_length,
            winding_rule: path.first().map_or(WindingRule::NonZero, |p| p.winding_rule),
        }
    }

    /// Returns the total pre-calculated length of the path.
    pub(crate) fn get_length(&self) -> f32 {
        self.total_length
    }

    /// Truncates the path to the specified distance.
    pub(crate) fn truncate(&self, distance: f32) -> Vec<PathElement> {
        if distance <= 0.0 || self.segments.is_empty() {
            return Vec::new();
        }
        if distance >= self.total_length {
            let commands = self.segments.iter().map(|s| s.command.clone()).collect();
            return vec![PathElement { commands, winding_rule: self.winding_rule }];
        }

        let mut new_commands = Vec::new();
        let mut length_traveled = 0.0;

        for segment in &self.segments {
            if length_traveled + segment.length > distance {
                // This is the segment to truncate.
                let remaining_dist = distance - length_traveled;
                let t = remaining_dist / segment.length;

                match segment.command {
                    PathCommand::LineTo { x, y } => {
                        let end_point = Point { x, y };
                        let new_end = segment.start_point.lerp(end_point, t);
                        new_commands.push(PathCommand::LineTo { x: new_end.x, y: new_end.y });
                    }
                    PathCommand::QuadTo { px, py, x, y } => {
                        let p0 = segment.start_point;
                        let p1 = Point { x: px, y: py };
                        let p2 = Point { x, y };
                        let t_final = Self::find_t_for_distance_quad(p0, p1, p2, remaining_dist);
                        let (_, p1, p2, _, _, _) = Self::subdivide_quad(p0, p1, p2, t_final);
                        new_commands.push(PathCommand::QuadTo {
                            px: p1.x,
                            py: p1.y,
                            x: p2.x,
                            y: p2.y,
                        });
                    }
                    PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                        let p0 = segment.start_point;
                        let p1 = Point { x: p1_x, y: p1_y };
                        let p2 = Point { x: p2_x, y: p2_y };
                        let p3 = Point { x, y };
                        let t_final =
                            Self::find_t_for_distance_cubic(p0, p1, p2, p3, remaining_dist);
                        let (_, p1, p2, p3, _, _, _) =
                            Self::subdivide_cubic(p0, p1, p2, p3, t_final);
                        new_commands.push(PathCommand::CubicTo {
                            p1_x: p1.x,
                            p1_y: p1.y,
                            p2_x: p2.x,
                            p2_y: p2.y,
                            x: p3.x,
                            y: p3.y,
                        });
                    }
                    PathCommand::Close => {
                        // This should be a line back to the start.
                        let subpath_start = self.find_subpath_start(segment.start_point);
                        let new_end = segment.start_point.lerp(subpath_start, t);
                        new_commands.push(PathCommand::LineTo { x: new_end.x, y: new_end.y });
                    }
                    // MoveTo has no length, so it can't be the final segment.
                    PathCommand::MoveTo { .. } => {}
                }
                // Since truncate returns a Vec<PathElement>, we need to wrap the commands
                return vec![PathElement {
                    commands: new_commands,
                    winding_rule: self.winding_rule,
                }];
            } else {
                new_commands.push(segment.command.clone());
                length_traveled += segment.length;
            }
        }
        vec![PathElement { commands: new_commands, winding_rule: self.winding_rule }]
    }

    // Helper to find the start of the subpath for a given point.
    fn find_subpath_start(&self, point: Point) -> Point {
        let mut subpath_start = Point::zero();
        for segment in &self.segments {
            if let PathCommand::MoveTo { x, y } = segment.command {
                subpath_start = Point { x, y };
            }
            if segment.start_point == point {
                return subpath_start;
            }
        }
        subpath_start
    }

    // Adaptive subdivision for quadratic Bézier length.
    fn quad_bezier_length(p0: Point, p1: Point, p2: Point) -> f32 {
        let line_length = (p2 - p0).length();
        let control_dist = (p1 - p0).length() + (p2 - p1).length();

        if (control_dist - line_length).abs() < SUBDIVISION_TOLERANCE {
            return line_length;
        }

        let (p0, p1, p2_mid, p2_end, _, _) = Self::subdivide_quad(p0, p1, p2, 0.5);
        Self::quad_bezier_length(p0, p1, p2_mid) + Self::quad_bezier_length(p2_mid, p2_end, p2)
    }

    // Adaptive subdivision for cubic Bézier length.
    fn cubic_bezier_length(p0: Point, p1: Point, p2: Point, p3: Point) -> f32 {
        let line_length = (p3 - p0).length();
        let control_dist = (p1 - p0).length() + (p2 - p1).length() + (p3 - p2).length();

        if (control_dist - line_length).abs() < SUBDIVISION_TOLERANCE {
            return line_length;
        }

        let (p0, p1, p2_mid, p3_mid, p3_p2, p3_p1, p3_end) =
            Self::subdivide_cubic(p0, p1, p2, p3, 0.5);
        Self::cubic_bezier_length(p0, p1, p2_mid, p3_mid)
            + Self::cubic_bezier_length(p3_mid, p3_p2, p3_p1, p3_end)
    }

    // De Casteljau's algorithm for subdividing a quadratic Bézier.
    fn subdivide_quad(
        p0: Point,
        p1: Point,
        p2: Point,
        t: f32,
    ) -> (Point, Point, Point, Point, Point, Point) {
        let p01 = p0.lerp(p1, t);
        let p12 = p1.lerp(p2, t);
        let p012 = p01.lerp(p12, t);
        (p0, p01, p012, p2, p12, p012)
    }

    // De Casteljau's algorithm for subdividing a cubic Bézier.
    fn subdivide_cubic(
        p0: Point,
        p1: Point,
        p2: Point,
        p3: Point,
        t: f32,
    ) -> (Point, Point, Point, Point, Point, Point, Point) {
        let p01 = p0.lerp(p1, t);
        let p12 = p1.lerp(p2, t);
        let p23 = p2.lerp(p3, t);
        let p012 = p01.lerp(p12, t);
        let p123 = p12.lerp(p23, t);
        let p0123 = p012.lerp(p123, t);
        (p0, p01, p012, p0123, p123, p23, p3)
    }

    // Find the parameter `t` for a given distance on a quadratic curve.
    fn find_t_for_distance_quad(p0: Point, p1: Point, p2: Point, distance: f32) -> f32 {
        let mut low = 0.0;
        let mut high = 1.0;
        for _ in 0..10 {
            // 10 iterations are enough for good precision
            let mid = (low + high) / 2.0;
            let (p0_s, p1_s, p2_s, _, _, _) = Self::subdivide_quad(p0, p1, p2, mid);
            let length = Self::quad_bezier_length(p0_s, p1_s, p2_s);
            if length < distance {
                low = mid;
            } else {
                high = mid;
            }
        }
        (low + high) / 2.0
    }

    // Find the parameter `t` for a given distance on a cubic curve.
    fn find_t_for_distance_cubic(p0: Point, p1: Point, p2: Point, p3: Point, distance: f32) -> f32 {
        let mut low = 0.0;
        let mut high = 1.0;
        for _ in 0..10 {
            // 10 iterations are enough for good precision
            let mid = (low + high) / 2.0;
            let (p0_s, p1_s, p2_s, p3_s, _, _, _) = Self::subdivide_cubic(p0, p1, p2, p3, mid);
            let length = Self::cubic_bezier_length(p0_s, p1_s, p2_s, p3_s);
            if length < distance {
                low = mid;
            } else {
                high = mid;
            }
        }
        (low + high) / 2.0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    macro_rules! assert_relative_eq {
        ($left:expr_2021, $right:expr_2021, epsilon = $epsilon:expr_2021) => {
            let left = $left as f32;
            let right = $right as f32;
            let epsilon = $epsilon as f32;
            if (left - right).abs() > epsilon {
                panic!(
                    "assertion failed: `(left - right).abs() <= epsilon`\n\
                     left: `{}`, right: `{}`, epsilon: `{}`",
                    left, right, epsilon
                );
            }
        };
    }

    fn sample_path() -> Vec<PathElement> {
        vec![PathElement {
            commands: vec![
                PathCommand::MoveTo { x: 0.0, y: 0.0 },
                PathCommand::LineTo { x: 100.0, y: 0.0 },
                PathCommand::LineTo { x: 100.0, y: 100.0 },
                PathCommand::QuadTo { px: 150.0, py: 150.0, x: 200.0, y: 100.0 },
                PathCommand::CubicTo {
                    p1_x: 250.0,
                    p1_y: 50.0,
                    p2_x: 300.0,
                    p2_y: 150.0,
                    x: 350.0,
                    y: 100.0,
                },
                PathCommand::Close,
            ],
            winding_rule: WindingRule::NonZero,
        }]
    }

    #[test]
    fn test_path_measure_new() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);

        assert_eq!(measure.segments.len(), 6);
        assert_relative_eq!(measure.total_length, 840.55, epsilon = 0.01);
        assert_eq!(measure.winding_rule, WindingRule::NonZero);
    }

    #[test]
    fn test_get_length() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        assert_relative_eq!(measure.get_length(), 840.55, epsilon = 0.01);
    }

    #[test]
    fn test_truncate_zero() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(0.0);
        assert!(truncated.is_empty());
    }

    #[test]
    fn test_truncate_full() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(measure.get_length());
        assert_eq!(truncated, path);
    }

    #[test]
    fn test_truncate_line() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(50.0);
        assert_eq!(truncated.len(), 1);
        assert_eq!(truncated[0].commands.len(), 2);
        assert_eq!(truncated[0].commands[0], PathCommand::MoveTo { x: 0.0, y: 0.0 });
        assert_eq!(truncated[0].commands[1], PathCommand::LineTo { x: 50.0, y: 0.0 });
    }

    #[test]
    fn test_truncate_past_line() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(150.0);
        assert_eq!(truncated.len(), 1);
        assert_eq!(truncated[0].commands.len(), 3);
        assert_eq!(truncated[0].commands[0], PathCommand::MoveTo { x: 0.0, y: 0.0 });
        assert_eq!(truncated[0].commands[1], PathCommand::LineTo { x: 100.0, y: 0.0 });
        assert_eq!(truncated[0].commands[2], PathCommand::LineTo { x: 100.0, y: 50.0 });
    }

    #[test]
    fn test_truncate_quad() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(250.0); // 200 (lines) + 50
        assert_eq!(truncated.len(), 1);
        assert_eq!(truncated[0].commands.len(), 4);
        if let PathCommand::QuadTo { .. } = truncated[0].commands[3] {
            // Correctly identified as a QuadTo
        } else {
            panic!("Expected QuadTo");
        }
    }

    #[test]
    fn test_truncate_cubic() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(400.0); // In the middle of the cubic
        assert_eq!(truncated.len(), 1);
        assert_eq!(truncated[0].commands.len(), 5);
        if let PathCommand::CubicTo { .. } = truncated[0].commands[4] {
            // Correctly identified as a CubicTo
        } else {
            panic!("Expected CubicTo");
        }
    }

    #[test]
    fn test_truncate_close() {
        let path = sample_path();
        let measure = PathMeasure::new(&path);
        let truncated = measure.truncate(800.0); // Almost at the end
        assert_eq!(truncated.len(), 1);
        assert_eq!(truncated[0].commands.len(), 6);
        if let PathCommand::LineTo { .. } = truncated[0].commands[5] {
            // Correctly identified as a LineTo (from Close)
        } else {
            panic!("Expected LineTo from Close");
        }
    }

    #[test]
    fn test_empty_path() {
        let path = Vec::new();
        let measure = PathMeasure::new(&path);
        assert_eq!(measure.segments.len(), 0);
        assert_eq!(measure.total_length, 0.0);
        assert_eq!(measure.winding_rule, WindingRule::NonZero);
        let truncated = measure.truncate(10.0);
        assert!(truncated.is_empty());
    }
}
