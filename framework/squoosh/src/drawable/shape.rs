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

use dc_bundle::path::path::WindingRule as DcWindingRule;
use dc_bundle::path::Path;
use dc_bundle::view_shape::view_shape::{
    Box as DcBox, RoundRect, Shape as DcViewShape, StrokeCap as DcStrokeCap, VectorArc,
    VectorPath as DcVectorPath, VectorRect,
};
use std::slice::Iter;
use std::sync::Arc;

use super::drawable::get_num_or_die;
use dc_bundle::variable::num_or_var::NumOrVarType;
use dc_bundle::variable::NumOrVar;
use protobuf::EnumOrUnknown;

/// The shape of a Container View from DesignCompose.
///
/// Contains all visible data from the view, except the rectangular bounds, which are
/// carried elsewhere (see SquooshView).
#[derive(Debug, Clone, PartialEq)]
pub enum Shape {
    /// A simple rectangle.
    Rect {
        /// Indicates if this shape is used as a mask.
        is_mask: bool,
    },
    /// A rectangle with rounded corners.
    RoundRect {
        /// Radii for each of the four corners: [top-left, top-right, bottom-right, bottom-left].
        corner_radii: [f32; 4],
        /// Smoothing applied to the corners.
        corner_smoothing: f32,
        /// Indicates if this shape is used as a mask.
        is_mask: bool,
    },
    /// A shape defined by a vector path.
    Path {
        /// A list of path elements defining the fill of the shape.
        paths: VectorPath,
        /// A list of path elements defining the stroke of the shape.
        strokes: VectorPath,
        /// The style of the stroke caps.
        stroke_cap: StrokeCap,
        /// Indicates if this shape is used as a mask.
        is_mask: bool,
    },
    /// An arc shape, typically part of a circle or ellipse.
    Arc {
        /// A list of path elements defining the fill of the arc.
        paths: VectorPath,
        /// A list of path elements defining the stroke of the arc.
        strokes: VectorPath,
        /// The style of the stroke caps.
        stroke_cap: StrokeCap,
        /// The starting angle of the arc in degrees.
        start_degrees: f32,
        /// The sweep angle of the arc in degrees.
        sweep_degrees: f32,
        /// The inner radius of the arc, used for creating ring-like shapes.
        inner_radius: f32,
        /// The radius of the corners of the arc.
        corner_radius: f32,
        /// Indicates if this shape is used as a mask.
        is_mask: bool,
    },
    /// A rectangle defined by a vector path.
    VectorRect {
        /// A list of path elements defining the fill of the vector rectangle.
        paths: VectorPath,
        /// A list of path elements defining the stroke of the vector rectangle.
        strokes: VectorPath,
        /// Radii for each of the four corners: [top-left, top-right, bottom-right, bottom-left].
        corner_radii: [f32; 4],
        /// Indicates if this shape is used as a mask.
        is_mask: bool,
    },
}

impl From<&DcViewShape> for Shape {
    /// Converts a DesignCompose `DcViewShape` into a Squoosh `Shape`.
    ///
    /// This function handles the translation of different shape types and their properties.
    fn from(shape: &DcViewShape) -> Self {
        match shape {
            DcViewShape::Rect(rect) => Shape::Rect { is_mask: rect.is_mask },
            DcViewShape::RoundRect(round_rect) => Shape::RoundRect {
                corner_radii: Self::get_corner_radii(&round_rect.corner_radii),
                corner_smoothing: round_rect.corner_smoothing,
                is_mask: round_rect.is_mask,
            },
            DcViewShape::Path(path) => Shape::Path {
                paths: path.paths.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                strokes: path.strokes.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                stroke_cap: path.stroke_cap.enum_value_or_default().into(),
                is_mask: path.is_mask,
            },
            DcViewShape::Arc(arc) => Shape::Arc {
                paths: arc.paths.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                strokes: arc.strokes.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                stroke_cap: arc.stroke_cap.enum_value_or_default().into(),
                inner_radius: arc.inner_radius,
                corner_radius: arc.corner_radius,
                start_degrees: arc.start_angle_degrees,
                sweep_degrees: arc.sweep_angle_degrees,
                is_mask: arc.is_mask,
            },
            DcViewShape::VectorRect(rect) => Shape::VectorRect {
                paths: rect.paths.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                strokes: rect.strokes.iter().map(Into::into).collect::<Vec<PathElement>>().into(),
                corner_radii: Self::get_corner_radii(&rect.corner_radii),
                is_mask: rect.is_mask,
            },
            shape => panic!("Invalid ViewShape encountered: {:?}", shape),
        }
    }
}

// TODO(b/394665950): Temporary conversion back to ViewShape from Shape, so that we don't have to
// do this refactor in one CL.
/// Converts a Squoosh `Shape` back into a DesignCompose `DcViewShape`.
///
/// Note: This is a temporary conversion and may be removed in the future.
impl From<&Shape> for DcViewShape {
    fn from(val: &Shape) -> Self {
        match val {
            Shape::Rect { is_mask } => {
                DcViewShape::Rect(DcBox { is_mask: *is_mask, ..Default::default() })
            }
            Shape::RoundRect { corner_radii, corner_smoothing, is_mask } => {
                let mut corner_radii_vec = Vec::new();
                for cr in corner_radii {
                    corner_radii_vec.push(NumOrVar {
                        NumOrVarType: Some(NumOrVarType::Num(*cr)),
                        ..Default::default()
                    });
                }
                DcViewShape::RoundRect(RoundRect {
                    corner_radii: corner_radii_vec,
                    corner_smoothing: *corner_smoothing,
                    is_mask: *is_mask,
                    ..Default::default()
                })
            }
            Shape::Path { paths, strokes, stroke_cap, is_mask } => {
                DcViewShape::Path(DcVectorPath {
                    paths: paths.iter().map(Into::into).collect(),
                    strokes: strokes.iter().map(Into::into).collect(),
                    stroke_cap: EnumOrUnknown::new(stroke_cap.into()),
                    is_mask: *is_mask,
                    ..Default::default()
                })
            }
            Shape::Arc {
                paths,
                strokes,
                stroke_cap,
                start_degrees,
                sweep_degrees,
                inner_radius,
                corner_radius,
                is_mask,
            } => DcViewShape::Arc(VectorArc {
                paths: paths.iter().map(Into::into).collect(),
                strokes: strokes.iter().map(Into::into).collect(),
                stroke_cap: EnumOrUnknown::new(stroke_cap.into()),
                start_angle_degrees: *start_degrees,
                sweep_angle_degrees: *sweep_degrees,
                inner_radius: *inner_radius,
                corner_radius: *corner_radius,
                is_mask: *is_mask,
                ..Default::default()
            }),
            Shape::VectorRect { paths, strokes, corner_radii, is_mask } => {
                let mut corner_radii_vec = Vec::new();
                for cr in corner_radii {
                    corner_radii_vec.push(NumOrVar {
                        NumOrVarType: Some(NumOrVarType::Num(*cr)),
                        ..Default::default()
                    });
                }
                DcViewShape::VectorRect(VectorRect {
                    paths: paths.iter().map(Into::into).collect(),
                    strokes: strokes.iter().map(Into::into).collect(),
                    corner_radii: corner_radii_vec,
                    is_mask: *is_mask,
                    ..Default::default()
                })
            }
        }
    }
}

impl Shape {
    fn get_corner_radii(radii: &[NumOrVar]) -> [f32; 4] {
        let mut nums = [0.0, 0.0, 0.0, 0.0];
        for i in 0..4 {
            nums[i] = get_num_or_die(&radii[i]);
        }
        nums
    }
}

/// A newtype for `Arc<Vec<PathElement>>` to represent a vector path.
/// This allows for easy cloning of paths without deep copying the underlying vector.
#[derive(Debug, Clone, PartialEq)]
pub struct VectorPath(Arc<Vec<PathElement>>);

impl From<Vec<PathElement>> for VectorPath {
    fn from(path: Vec<PathElement>) -> Self {
        VectorPath(Arc::new(path))
    }
}

impl std::ops::Deref for VectorPath {
    type Target = Vec<PathElement>;

    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for VectorPath {
    fn deref_mut(&mut self) -> &mut Self::Target {
        // This requires Arc to be mutable, which it isn't directly. Instead, we'll clone the Arc's
        // content if it's shared, ensuring we have a unique mutable reference.
        // If there are other references to the Arc, this will create a new Arc, effectively
        // making a mutable copy-on-write behavior.
        Arc::make_mut(&mut self.0)
    }
}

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
    fn test_shape_rect_round_trip() {
        let original_shape = Shape::Rect { is_mask: true };
        let dc_shape: DcViewShape = (&original_shape).into();
        let new_shape = Shape::from(&dc_shape);
        assert_eq!(original_shape, new_shape);
    }

    #[test]
    fn test_shape_round_rect_round_trip() {
        let original_shape = Shape::RoundRect {
            corner_radii: [1.0, 2.0, 3.0, 4.0],
            corner_smoothing: 0.5,
            is_mask: false,
        };
        let dc_shape: DcViewShape = (&original_shape).into();
        let new_shape = Shape::from(&dc_shape);
        assert_eq!(original_shape, new_shape);
    }

    #[test]
    fn test_shape_path_round_trip() {
        let original_shape = Shape::Path {
            paths: vec![PathElement {
                commands: vec![PathCommand::MoveTo { x: 1.0, y: 2.0 }],
                winding_rule: WindingRule::EvenOdd,
            }]
            .into(),
            strokes: vec![].into(),
            stroke_cap: StrokeCap::Round,
            is_mask: true,
        };
        let dc_shape: DcViewShape = (&original_shape).into();
        let new_shape = Shape::from(&dc_shape);
        assert_eq!(original_shape, new_shape);
    }

    #[test]
    fn test_shape_arc_round_trip() {
        let original_shape = Shape::Arc {
            paths: vec![].into(),
            strokes: vec![].into(),
            stroke_cap: StrokeCap::Square,
            start_degrees: 10.0,
            sweep_degrees: 90.0,
            inner_radius: 5.0,
            corner_radius: 2.0,
            is_mask: false,
        };
        let dc_shape: DcViewShape = (&original_shape).into();
        let new_shape = Shape::from(&dc_shape);
        assert_eq!(original_shape, new_shape);
    }

    #[test]
    fn test_shape_vector_rect_round_trip() {
        let original_shape = Shape::VectorRect {
            paths: vec![].into(),
            strokes: vec![].into(),
            corner_radii: [5.0, 6.0, 7.0, 8.0],
            is_mask: true,
        };
        let dc_shape: DcViewShape = (&original_shape).into();
        let new_shape = Shape::from(&dc_shape);
        assert_eq!(original_shape, new_shape);
    }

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
}
