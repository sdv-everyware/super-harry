/*
 * Copyright (C) 2026 The Android Open Source Project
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

use dc_bundle::path::path::WindingRule as DcWindingRule;
use dc_bundle::path::Path;
use dc_bundle::view_shape::view_shape::StrokeCap as DcStrokeCap;
use protobuf::EnumOrUnknown;
use std::slice::Iter;

/// A section of a Path, Arc, or VectorRect shape.
#[derive(Debug, Clone, PartialEq)]
pub struct PathElement {
    /// A list of commands that define the geometry of this path element.
    pub commands: Vec<PathCommand>,
    /// The rule used to determine how to fill this path element.
    pub winding_rule: WindingRule,
}

/// A single command used for drawing paths. A PathElement is composed of a list of PathCommands.
#[derive(Debug, Clone, PartialEq)]
pub enum PathCommand {
    /// Moves the current point to the specified coordinates (x, y).
    MoveTo {
        /// The x-coordinate of the new current point.
        x: f32,
        /// The y-coordinate of the new current point.
        y: f32,
    },
    /// Draws a straight line from the current point to the specified coordinates (x, y).
    LineTo {
        /// The x-coordinate of the line's end point.
        x: f32,
        /// The y-coordinate of the line's end point.
        y: f32,
    },
    /// Draws a cubic Bézier curve from the current point to (x, y),
    /// using (p1_x, p1_y) and (p2_x, p2_y) as control points.
    CubicTo {
        /// The x-coordinate of the first control point.
        p1_x: f32,
        /// The y-coordinate of the first control point.
        p1_y: f32,
        /// The x-coordinate of the second control point.
        p2_x: f32,
        /// The y-coordinate of the second control point.
        p2_y: f32,
        /// The x-coordinate of the curve's end point.
        x: f32,
        /// The y-coordinate of the curve's end point.
        y: f32,
    },
    /// Draws a quadratic Bézier curve from the current point to (x, y), using (px, py) as the control point.
    QuadTo {
        /// The x-coordinate of the control point.
        px: f32,
        /// The y-coordinate of the control point.
        py: f32,
        /// The x-coordinate of the curve's end point.
        x: f32,
        /// The y-coordinate of the curve's end point.
        y: f32,
    },
    /// Closes the current subpath by drawing a straight line from the current point to the start point.
    Close,
}

/// Constant representing the 'MoveTo' path command type.
pub const PATH_COMMAND_MOVE_TO: u8 = 0;
/// Constant representing the 'LineTo' path command type.
pub const PATH_COMMAND_LINE_TO: u8 = 1;
/// Constant representing the 'CubicTo' path command type.
pub const PATH_COMMAND_CUBIC_TO: u8 = 2;
/// Constant representing the 'QuadTo' path command type.
pub const PATH_COMMAND_QUAD_TO: u8 = 3;
/// Constant representing the 'Close' path command type.
pub const PATH_COMMAND_CLOSE: u8 = 4;

impl PathCommand {
    /// Creates a `PathCommand` from a raw command type and an iterator over coordinate data.
    ///
    /// # Arguments
    /// * `command_type`: A `u8` representing the type of path command.
    /// * `data`: An iterator over `f32` values representing the coordinates for the command.
    ///
    /// # Returns
    /// A `Result` containing the `PathCommand` on success, or an error string on failure.
    pub fn from_path_command_u8(
        command_type: u8,
        data: &mut Iter<f32>,
    ) -> Result<PathCommand, String> {
        match command_type {
            PATH_COMMAND_MOVE_TO => {
                let x = data.next().ok_or("Missing x for MoveTo")?;
                let y = data.next().ok_or("Missing y for MoveTo")?;
                Ok(PathCommand::MoveTo { x: *x, y: *y })
            }
            PATH_COMMAND_LINE_TO => {
                let x = data.next().ok_or("Missing x for LineTo")?;
                let y = data.next().ok_or("Missing y for LineTo")?;
                Ok(PathCommand::LineTo { x: *x, y: *y })
            }
            PATH_COMMAND_CUBIC_TO => {
                let x1 = data.next().ok_or("Missing x1 for CubicTo")?;
                let y1 = data.next().ok_or("Missing y1 for CubicTo")?;
                let x2 = data.next().ok_or("Missing x2 for CubicTo")?;
                let y2 = data.next().ok_or("Missing y2 for CubicTo")?;
                let x = data.next().ok_or("Missing x for CubicTo")?;
                let y = data.next().ok_or("Missing y for CubicTo")?;
                Ok(PathCommand::CubicTo {
                    p1_x: *x1,
                    p1_y: *y1,
                    p2_x: *x2,
                    p2_y: *y2,
                    x: *x,
                    y: *y,
                })
            }
            PATH_COMMAND_QUAD_TO => {
                let x1 = data.next().ok_or("Missing x1 for QuadTo")?;
                let y1 = data.next().ok_or("Missing y1 for QuadTo")?;
                let x = data.next().ok_or("Missing x for QuadTo")?;
                let y = data.next().ok_or("Missing y for QuadTo")?;
                Ok(PathCommand::QuadTo { px: *x1, py: *y1, x: *x, y: *y })
            }
            PATH_COMMAND_CLOSE => Ok(PathCommand::Close),
            _ => Err(format!("Invalid command type: {}", command_type)),
        }
    }

    /// Returns the raw `u8` command type for this `PathCommand`.
    pub fn get_command_type_u8(&self) -> u8 {
        match self {
            PathCommand::MoveTo { .. } => PATH_COMMAND_MOVE_TO,
            PathCommand::LineTo { .. } => PATH_COMMAND_LINE_TO,
            PathCommand::CubicTo { .. } => PATH_COMMAND_CUBIC_TO,
            PathCommand::QuadTo { .. } => PATH_COMMAND_QUAD_TO,
            PathCommand::Close => PATH_COMMAND_CLOSE,
        }
    }
}

/// Converts a DesignCompose `Path` into a Squoosh `PathElement`.
impl From<&Path> for PathElement {
    fn from(path: &Path) -> Self {
        let mut commands = Vec::new();
        let mut data = path.data.iter();
        for &command in &path.commands {
            match PathCommand::from_path_command_u8(command, &mut data) {
                Ok(path_command) => commands.push(path_command),
                Err(err) => {
                    panic!("Error processing command {}: {}", command, err);
                }
            }
        }
        PathElement { commands, winding_rule: path.winding_rule.enum_value_or_default().into() }
    }
}

/// Converts a Squoosh `PathElement` back into a DesignCompose `Path`.
impl From<&PathElement> for Path {
    fn from(val: &PathElement) -> Self {
        let mut commands = Vec::new();
        let mut data = Vec::new();
        for command in &val.commands {
            match command {
                PathCommand::MoveTo { x, y } => {
                    commands.push(command.get_command_type_u8());
                    data.push(*x);
                    data.push(*y);
                }
                PathCommand::LineTo { x, y } => {
                    commands.push(command.get_command_type_u8());
                    data.push(*x);
                    data.push(*y);
                }
                PathCommand::CubicTo { p1_x, p1_y, p2_x, p2_y, x, y } => {
                    commands.push(command.get_command_type_u8());
                    data.push(*p1_x);
                    data.push(*p1_y);
                    data.push(*p2_x);
                    data.push(*p2_y);
                    data.push(*x);
                    data.push(*y);
                }
                PathCommand::QuadTo { px, py, x, y } => {
                    commands.push(command.get_command_type_u8());
                    data.push(*px);
                    data.push(*py);
                    data.push(*x);
                    data.push(*y);
                }
                PathCommand::Close => {
                    commands.push(command.get_command_type_u8());
                }
            }
        }
        Path {
            commands,
            data,
            winding_rule: EnumOrUnknown::new((&val.winding_rule).into()),
            ..Default::default()
        }
    }
}

/// The visible cap to be drawn at the end of a Path or Arc shape.
///
/// Currently, only None, Round, and Square are supported by the HAR.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum StrokeCap {
    /// Stroke cap style is not specified.
    Unspecified = 0,
    /// No cap; the stroke ends abruptly.
    None = 1,
    /// Rounded cap.
    Round = 2,
    /// Square cap.
    Square = 3,
    /// Line arrow cap (unsupported).
    LineArrow = 4,
    /// Triangle arrow cap (unsupported).
    TriangleArrow = 5,
    /// Filled circle cap (unsupported).
    CircleFilled = 6,
    /// Filled diamond cap (unsupported).
    DiamondFilled = 7,
}

impl From<DcStrokeCap> for StrokeCap {
    /// Converts a DesignCompose `DcStrokeCap` into a Squoosh `StrokeCap`.
    fn from(value: DcStrokeCap) -> Self {
        match value {
            DcStrokeCap::STROKE_CAP_UNSPECIFIED => StrokeCap::Unspecified,
            DcStrokeCap::STROKE_CAP_NONE => StrokeCap::None,
            DcStrokeCap::STROKE_CAP_ROUND => StrokeCap::Round,
            DcStrokeCap::STROKE_CAP_SQUARE => StrokeCap::Square,
            DcStrokeCap::STROKE_CAP_LINE_ARROW => StrokeCap::LineArrow,
            DcStrokeCap::STROKE_CAP_TRIANGLE_ARROW => StrokeCap::TriangleArrow,
            DcStrokeCap::STROKE_CAP_CIRCLE_FILLED => StrokeCap::CircleFilled,
            DcStrokeCap::STROKE_CAP_DIAMOND_FILLED => StrokeCap::DiamondFilled,
        }
    }
}

impl From<&StrokeCap> for DcStrokeCap {
    /// Converts a Squoosh `StrokeCap` back into a DesignCompose `DcStrokeCap`.
    fn from(val: &StrokeCap) -> Self {
        match val {
            StrokeCap::Unspecified => DcStrokeCap::STROKE_CAP_UNSPECIFIED,
            StrokeCap::None => DcStrokeCap::STROKE_CAP_NONE,
            StrokeCap::Round => DcStrokeCap::STROKE_CAP_ROUND,
            StrokeCap::Square => DcStrokeCap::STROKE_CAP_SQUARE,
            StrokeCap::LineArrow => DcStrokeCap::STROKE_CAP_LINE_ARROW,
            StrokeCap::TriangleArrow => DcStrokeCap::STROKE_CAP_TRIANGLE_ARROW,
            StrokeCap::CircleFilled => DcStrokeCap::STROKE_CAP_CIRCLE_FILLED,
            StrokeCap::DiamondFilled => DcStrokeCap::STROKE_CAP_DIAMOND_FILLED,
        }
    }
}

/// The rule used to determine how to fill closed paths.
///
/// The interior of a path can be conceptualized by imagining drawing a ray from the far left
/// to the far right through the path. The ray will eventually cross a path boundary, and the
/// direction of the boundary can be used to determine if the ray is crossing into or out of the
/// path. Based on the WindingRule, we can count the number of crossings to determine whether any
/// given pixel is in the path's interior.
/// - NonZero: A point is considered inside the path if the number of ray crossings into the path
///   exceeds the number of ray crossings out of the path.
/// - EvenOdd: A point is considered inside the path if the difference between entry crossings and
///   exit crossings is odd, otherwise it is considered outside.
/// - Unspecified and None: Currently treated the same as NonZero.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum WindingRule {
    /// Winding rule is not specified.
    Unspecified = 0,
    /// Non-zero winding rule.
    NonZero = 1,
    /// Even-odd winding rule.
    EvenOdd = 2,
    /// No specific winding rule (often defaults to NonZero).
    None = 3,
}

impl From<DcWindingRule> for WindingRule {
    /// Converts a DesignCompose `DcWindingRule` into a Squoosh `WindingRule`.
    fn from(value: DcWindingRule) -> Self {
        match value {
            DcWindingRule::WINDING_RULE_UNSPECIFIED => WindingRule::Unspecified,
            DcWindingRule::WINDING_RULE_NON_ZERO => WindingRule::NonZero,
            DcWindingRule::WINDING_RULE_EVEN_ODD => WindingRule::EvenOdd,
            DcWindingRule::WINDING_RULE_NONE => WindingRule::None,
        }
    }
}

impl From<&WindingRule> for DcWindingRule {
    /// Converts a Squoosh `WindingRule` back into a DesignCompose `DcWindingRule`.
    fn from(val: &WindingRule) -> Self {
        match val {
            WindingRule::Unspecified => DcWindingRule::WINDING_RULE_UNSPECIFIED,
            WindingRule::NonZero => DcWindingRule::WINDING_RULE_NON_ZERO,
            WindingRule::EvenOdd => DcWindingRule::WINDING_RULE_EVEN_ODD,
            WindingRule::None => DcWindingRule::WINDING_RULE_NONE,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_path_element_from_dc_path() {
        let dc_path = Path {
            commands: vec![PATH_COMMAND_MOVE_TO, PATH_COMMAND_LINE_TO],
            data: vec![10.0, 20.0, 30.0, 40.0],
            winding_rule: EnumOrUnknown::new(DcWindingRule::WINDING_RULE_EVEN_ODD),
            ..Default::default()
        };
        let path_element = PathElement::from(&dc_path);
        assert_eq!(path_element.commands.len(), 2);
        assert_eq!(path_element.commands[0], PathCommand::MoveTo { x: 10.0, y: 20.0 });
        assert_eq!(path_element.commands[1], PathCommand::LineTo { x: 30.0, y: 40.0 });
        assert_eq!(path_element.winding_rule, WindingRule::EvenOdd);
    }

    #[test]
    fn test_path_element_to_dc_path() {
        let path_element = PathElement {
            commands: vec![
                PathCommand::MoveTo { x: 10.0, y: 20.0 },
                PathCommand::LineTo { x: 30.0, y: 40.0 },
                PathCommand::Close,
            ],
            winding_rule: WindingRule::NonZero,
        };
        let dc_path: Path = (&path_element).into();
        assert_eq!(
            dc_path.commands,
            vec![PATH_COMMAND_MOVE_TO, PATH_COMMAND_LINE_TO, PATH_COMMAND_CLOSE]
        );
        assert_eq!(dc_path.data, vec![10.0, 20.0, 30.0, 40.0]);
        assert_eq!(
            dc_path.winding_rule.enum_value_or_default(),
            DcWindingRule::WINDING_RULE_NON_ZERO
        );
    }

    #[test]
    fn test_stroke_cap_conversion() {
        assert_eq!(StrokeCap::from(DcStrokeCap::STROKE_CAP_ROUND), StrokeCap::Round);
        let dc_stroke_cap: DcStrokeCap = (&StrokeCap::Square).into();
        assert_eq!(dc_stroke_cap, DcStrokeCap::STROKE_CAP_SQUARE);
    }

    #[test]
    fn test_winding_rule_conversion() {
        assert_eq!(WindingRule::from(DcWindingRule::WINDING_RULE_EVEN_ODD), WindingRule::EvenOdd);
        let dc_winding_rule: DcWindingRule = (&WindingRule::NonZero).into();
        assert_eq!(dc_winding_rule, DcWindingRule::WINDING_RULE_NON_ZERO);
    }

    #[test]
    #[should_panic(expected = "Error processing command 99")]
    fn test_path_element_from_dc_path_invalid_command() {
        let dc_path = Path { commands: vec![99], data: vec![], ..Default::default() };
        let _path_element = PathElement::from(&dc_path);
    }

    #[test]
    #[should_panic(expected = "Missing y for MoveTo")]
    fn test_path_element_from_dc_path_missing_data() {
        let dc_path =
            Path { commands: vec![PATH_COMMAND_MOVE_TO], data: vec![10.0], ..Default::default() };
        let _path_element = PathElement::from(&dc_path);
    }

    #[test]
    fn test_path_element_from_dc_path_extra_data() {
        let dc_path = Path {
            commands: vec![PATH_COMMAND_MOVE_TO],
            data: vec![10.0, 20.0, 30.0],
            ..Default::default()
        };
        let path_element = PathElement::from(&dc_path);
        assert_eq!(path_element.commands.len(), 1);
        assert_eq!(path_element.commands[0], PathCommand::MoveTo { x: 10.0, y: 20.0 });
    }

    #[test]
    fn test_path_element_from_dc_path_empty() {
        let dc_path = Path {
            commands: vec![],
            data: vec![],
            winding_rule: EnumOrUnknown::new(DcWindingRule::WINDING_RULE_UNSPECIFIED),
            ..Default::default()
        };
        let path_element = PathElement::from(&dc_path);
        assert!(path_element.commands.is_empty());
        assert_eq!(path_element.winding_rule, WindingRule::Unspecified);
    }

    #[test]
    fn test_path_element_all_commands_round_trip() {
        let original = PathElement {
            commands: vec![
                PathCommand::MoveTo { x: -1.0, y: 2.5 },
                PathCommand::LineTo { x: 3.0, y: -4.2 },
                PathCommand::CubicTo { p1_x: 0.1, p1_y: 0.2, p2_x: 0.3, p2_y: 0.4, x: 5.0, y: 6.0 },
                PathCommand::QuadTo { px: 0.5, py: 0.6, x: 7.0, y: 8.0 },
                PathCommand::Close,
            ],
            winding_rule: WindingRule::EvenOdd,
        };

        let dc_path: Path = (&original).into();
        let converted = PathElement::from(&dc_path);
        assert_eq!(original, converted);
    }

    #[test]
    fn test_path_element_extreme_values_round_trip() {
        let original = PathElement {
            commands: vec![
                PathCommand::MoveTo { x: f32::INFINITY, y: f32::NEG_INFINITY },
                PathCommand::LineTo { x: f32::MAX, y: f32::MIN },
                PathCommand::LineTo { x: 0.0, y: -0.0 },
            ],
            winding_rule: WindingRule::None,
        };

        let dc_path: Path = (&original).into();
        let converted = PathElement::from(&dc_path);
        assert_eq!(original.commands.len(), converted.commands.len());
        assert_eq!(original, converted);
    }

    #[test]
    fn test_all_stroke_caps_round_trip() {
        let caps = vec![
            StrokeCap::Unspecified,
            StrokeCap::None,
            StrokeCap::Round,
            StrokeCap::Square,
            StrokeCap::LineArrow,
            StrokeCap::TriangleArrow,
            StrokeCap::CircleFilled,
            StrokeCap::DiamondFilled,
        ];
        for cap in caps {
            let dc_cap: DcStrokeCap = (&cap).into();
            let converted = StrokeCap::from(dc_cap);
            assert_eq!(cap, converted);
        }
    }

    #[test]
    fn test_all_winding_rules_round_trip() {
        let rules = vec![
            WindingRule::Unspecified,
            WindingRule::NonZero,
            WindingRule::EvenOdd,
            WindingRule::None,
        ];
        for rule in rules {
            let dc_rule: DcWindingRule = (&rule).into();
            let converted = WindingRule::from(dc_rule);
            assert_eq!(rule, converted);
        }
    }

    #[test]
    fn test_stress_differential_conversions() {
        struct SimpleRng {
            state: u64,
        }

        impl SimpleRng {
            fn new(seed: u64) -> Self {
                Self { state: seed }
            }

            fn next_u32(&mut self) -> u32 {
                self.state = self.state.wrapping_mul(1664525).wrapping_add(1013904223);
                (self.state >> 32) as u32
            }

            fn next_f32(&mut self) -> f32 {
                let r = self.next_u32();
                match r % 10 {
                    0 => 0.0,
                    1 => -0.0,
                    2 => f32::INFINITY,
                    3 => f32::NEG_INFINITY,
                    4 => f32::NAN,
                    5 => f32::MAX,
                    6 => f32::MIN,
                    7 => 1e-40, // Subnormal
                    _ => {
                        let val = r as f32 / u32::MAX as f32;
                        (val - 0.5) * 20000.0
                    }
                }
            }

            fn next_winding_rule(&mut self) -> WindingRule {
                match self.next_u32() % 4 {
                    0 => WindingRule::Unspecified,
                    1 => WindingRule::NonZero,
                    2 => WindingRule::EvenOdd,
                    _ => WindingRule::None,
                }
            }

            fn next_stroke_cap(&mut self) -> StrokeCap {
                match self.next_u32() % 8 {
                    0 => StrokeCap::Unspecified,
                    1 => StrokeCap::None,
                    2 => StrokeCap::Round,
                    3 => StrokeCap::Square,
                    4 => StrokeCap::LineArrow,
                    5 => StrokeCap::TriangleArrow,
                    6 => StrokeCap::CircleFilled,
                    _ => StrokeCap::DiamondFilled,
                }
            }

            fn next_path_command(&mut self) -> PathCommand {
                match self.next_u32() % 5 {
                    0 => PathCommand::MoveTo { x: self.next_f32(), y: self.next_f32() },
                    1 => PathCommand::LineTo { x: self.next_f32(), y: self.next_f32() },
                    2 => PathCommand::CubicTo {
                        p1_x: self.next_f32(),
                        p1_y: self.next_f32(),
                        p2_x: self.next_f32(),
                        p2_y: self.next_f32(),
                        x: self.next_f32(),
                        y: self.next_f32(),
                    },
                    3 => PathCommand::QuadTo {
                        px: self.next_f32(),
                        py: self.next_f32(),
                        x: self.next_f32(),
                        y: self.next_f32(),
                    },
                    _ => PathCommand::Close,
                }
            }
        }

        fn float_eq(a: f32, b: f32) -> bool {
            if a.is_nan() && b.is_nan() {
                true
            } else {
                a == b
            }
        }

        fn command_eq(a: &PathCommand, b: &PathCommand) -> bool {
            match (a, b) {
                (PathCommand::MoveTo { x: ax, y: ay }, PathCommand::MoveTo { x: bx, y: by }) => {
                    float_eq(*ax, *bx) && float_eq(*ay, *by)
                }
                (PathCommand::LineTo { x: ax, y: ay }, PathCommand::LineTo { x: bx, y: by }) => {
                    float_eq(*ax, *bx) && float_eq(*ay, *by)
                }
                (
                    PathCommand::CubicTo {
                        p1_x: ax1,
                        p1_y: ay1,
                        p2_x: ax2,
                        p2_y: ay2,
                        x: ax,
                        y: ay,
                    },
                    PathCommand::CubicTo {
                        p1_x: bx1,
                        p1_y: by1,
                        p2_x: bx2,
                        p2_y: by2,
                        x: bx,
                        y: by,
                    },
                ) => {
                    float_eq(*ax1, *bx1)
                        && float_eq(*ay1, *by1)
                        && float_eq(*ax2, *bx2)
                        && float_eq(*ay2, *by2)
                        && float_eq(*ax, *bx)
                        && float_eq(*ay, *by)
                }
                (
                    PathCommand::QuadTo { px: ax1, py: ay1, x: ax, y: ay },
                    PathCommand::QuadTo { px: bx1, py: by1, x: bx, y: by },
                ) => {
                    float_eq(*ax1, *bx1)
                        && float_eq(*ay1, *by1)
                        && float_eq(*ax, *bx)
                        && float_eq(*ay, *by)
                }
                (PathCommand::Close, PathCommand::Close) => true,
                _ => false,
            }
        }

        let mut rng = SimpleRng::new(1337);

        // Run 5000 random differential iterations
        for i in 0..5000 {
            let num_commands = rng.next_u32() % 100;
            let mut commands = Vec::new();
            for _ in 0..num_commands {
                commands.push(rng.next_path_command());
            }
            let winding_rule = rng.next_winding_rule();
            let original_elem = PathElement { commands, winding_rule };

            // Convert to DesignCompose Path
            let dc_path: Path = (&original_elem).into();

            // Convert back
            let converted_elem = PathElement::from(&dc_path);

            // Assert exact equivalence
            assert_eq!(
                original_elem.winding_rule, converted_elem.winding_rule,
                "Iteration {} winding rule mismatch",
                i
            );
            assert_eq!(
                original_elem.commands.len(),
                converted_elem.commands.len(),
                "Iteration {} command length mismatch",
                i
            );
            for (idx, (a, b)) in
                original_elem.commands.iter().zip(converted_elem.commands.iter()).enumerate()
            {
                assert!(
                    command_eq(a, b),
                    "Iteration {} command {} mismatch: {:?} vs {:?}",
                    i,
                    idx,
                    a,
                    b
                );
            }

            // StrokeCap roundtrip
            let original_cap = rng.next_stroke_cap();
            let dc_cap: DcStrokeCap = (&original_cap).into();
            let converted_cap = StrokeCap::from(dc_cap);
            assert_eq!(original_cap, converted_cap, "Iteration {} stroke cap mismatch", i);
        }
    }

    #[test]
    fn test_stress_malformed_inputs() {
        use std::panic::catch_unwind;

        // 1. Missing data for MoveTo
        let dc_path_missing = Path {
            commands: vec![PATH_COMMAND_MOVE_TO],
            data: vec![10.0], // only 1 float, needs 2
            ..Default::default()
        };
        let result = catch_unwind(|| {
            let _path_element = PathElement::from(&dc_path_missing);
        });
        assert!(result.is_err(), "Expected panic on missing data");

        // 2. Invalid command code
        let dc_path_invalid_cmd = Path { commands: vec![99], data: vec![], ..Default::default() };
        let result = catch_unwind(|| {
            let _path_element = PathElement::from(&dc_path_invalid_cmd);
        });
        assert!(result.is_err(), "Expected panic on invalid command code");
    }
}
