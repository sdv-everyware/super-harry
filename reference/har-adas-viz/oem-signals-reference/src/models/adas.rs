// Copyright (C) 2024 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use adas_renderer::model;
use viz_framework::Color;

/// Type of object that can be included in the visualization
#[derive(Debug, Clone, PartialEq)]
pub struct CarVizObjectType {
    /// Internal index mapped to a specific model.
    pub index: usize,
    /// Width of the object's model.
    pub width: f32,
    /// Height of the object's model.
    pub height: f32,
    /// Length of the object's model.
    pub length: f32,
    /// Applied material customizations for this object type.
    pub material_customizations: Option<Vec<adas_renderer::MaterialCustomization<'static>>>,
    /// Applied node transforms for this object type.
    pub node_customizations: Option<Vec<adas_renderer::NodeCustomization<'static>>>,
    /// Overall base opacity for this object type.
    pub opacity: f32,
}

/// How is an object being tracked?
#[derive(Clone, Debug, PartialEq)]
pub enum CarVizObjectTrackingState {
    /// The object is visible (has been detected), so should appear dimmed/translucent.
    Visible,
    /// The object is being tracked or is controlled to (e.g.: cut-in but not lead)
    Tracked,
    /// The object is the lead vehicle or closest-in-path-vehicle for ACC, so should be highlighted
    Lead,
    /// The object is causing a warning, so should be highlighted red.
    Warn,
    /// The object is causing a warning, carrying additional information in its alpha channel
    WarnWithAlphaMask(u8),
    /// The object should be rendered with the enclosed R, G, B, A values (between 0-1).
    Custom(f32, f32, f32, f32),
    /// The object should be rendered with material and node customizations; this permits complete control
    /// over the glTF 2.0 Physically-based Rendering material model, and transform control over each node
    /// in the model.
    MaterialTransform {
        /// The list of material customizations. The material names must be `&'static str` (e.g. a compile-time
        /// constant string).
        material: Vec<adas_renderer::MaterialCustomization<'static>>,
        /// The list of node transform customizations. The node names must be `&'static str` (e.g.: a compile-time
        /// constant string).
        node_customizations: Vec<adas_renderer::NodeCustomization<'static>>,
        /// Group opacity applied to the entire model (the model is rendered to the depth buffer, then rendered to
        /// the color buffer with depth testing to prevent occluded faces appearing thru translucency in the final
        /// image).
        opacity: f32,
    },
    /// Do not apply tracking style to this object.
    Ignore,
}
/// Definition of an object for the ADAS visualization to render.
#[derive(Clone, Debug, PartialEq)]
pub struct CarVizObject {
    /// All objects must have a unique id (within a single frame)
    pub id: u64,
    /// The object type
    pub object_type: CarVizObjectType,
    /// How we're tracking the object.
    pub tracking_state: CarVizObjectTrackingState,
    /// The lateral offset from the center of the ego vehicle, in meters.
    pub lateral_offset: f32,
    /// The distance from the center of the ego vehicle's front bumper, in meters. +ve is into the distance ahead of the ego car.
    pub longitudinal_offset: f32,
    /// The height of the object off of the ground.
    pub ground_offset: f32,
    /// The object's heading in degrees. 0deg is facing in the same direction as the ego vehicle.
    pub heading: f32,
}

/// The body paint customization for the ego vehicle.
#[derive(Copy, Debug, Clone, PartialEq)]
pub struct CarVizBodyPaint {
    /// The color of the body paint in 8-bit linear color.
    pub color: (u8, u8, u8),
    /// The metallic factor of the body paint (unused if the model uses a texture for a variable metallic factor over the paint).
    pub metallic: f32,
    /// The roughness factor of the body paint (unused if the model uses a texture for a variable roughness factor over the paint).
    pub roughness: f32,
}

/// Type of lane line to render
#[derive(Debug, Copy, Clone, PartialEq)]
pub enum LineType {
    /// Solid lane line
    Solid,
    /// Dashed lane line, with dash length.
    Dashed(u32),
    /// Double solid lane line
    DoubleSolid,
    /// Botts dots
    BottsDots,
}

/// Lane line description; a lane line is a series of points with a given width, color and line type.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneBoundary {
    /// The path of the spline in (longitudinal_offset, latitudinal_offset) pairs.
    pub spline: Vec<(f32, f32)>,
    /// The line type, dashed or solid.
    pub line_type: LineType,
    /// The width of the line.
    pub width: f32,
    /// The color of the line (if the default shader is used).
    pub color: Color,
    /// The id of the line.
    pub id: u32,
    /// An optional custom shader to render the line with. The values of the specified uniforms in the
    /// shader definition will be passed in at render time.
    pub shader: Option<model::Shader>,
}
impl LaneBoundary {
    /// Creates a default solid line from a given path and width.
    pub fn new(spline: Vec<(f32, f32)>, width: f32) -> LaneBoundary {
        LaneBoundary {
            spline,
            line_type: LineType::Solid,
            width,
            color: Color::from_u8s(78, 126, 168, 255), // Default blue color,
            id: 0,
            shader: None,
        }
    }
    /// Sets a new color.
    pub fn color(self, color: Color) -> Self {
        LaneBoundary { color, ..self }
    }
    /// Sets a new line type.
    pub fn line_type(self, line_type: LineType) -> Self {
        LaneBoundary { line_type, ..self }
    }
    /// Assigns a custom shader configuration.
    pub fn shader(self, shader: model::Shader) -> Self {
        LaneBoundary { shader: Some(shader), ..self }
    }
}

/// LaneSurface describes a lane highlight in terms of a left & right point series, and a highlight color.
#[derive(Debug, Clone, PartialEq)]
pub struct LaneSurface {
    /// The path of the left edge of the lane highlight in (longitudinal_offset, latitudinal_offset) points.
    pub left_spline: Vec<(f32, f32)>,
    /// The path of the right edge of the lane highlight in (longitudinal_offset, latitudinal_offset) points.
    pub right_spline: Vec<(f32, f32)>,
    /// The color of the lane highlight (if the default shader is used).
    pub color: Color,
    /// An optional custom shader to use.
    pub shader: Option<model::Shader>,
    /// Optional left line id
    pub left_line_id: Option<u32>,
    /// Optional right line id
    pub right_line_id: Option<u32>,
    /// id for this lane
    pub id: Option<u32>,
    /// Optional ground offset (y) value for this lane (default is 0)
    pub ground_offset: Option<f32>,
}
impl LaneSurface {
    /// Constructs a lane surface from its boundary definitions.
    pub fn new(left: Vec<(f32, f32)>, right: Vec<(f32, f32)>) -> LaneSurface {
        LaneSurface {
            left_spline: left,
            right_spline: right,
            color: Color::from_u8s(177, 203, 226, 128), // Default light blue color, translucent
            shader: None,
            left_line_id: None,
            right_line_id: None,
            id: None,
            ground_offset: None,
        }
    }
    /// Sets the fill color.
    pub fn color(self, color: Color) -> Self {
        LaneSurface { color, ..self }
    }
    /// Sets a distinct rendering material pattern.
    pub fn shader(self, shader: model::Shader) -> Self {
        LaneSurface { shader: Some(shader), ..self }
    }
    /// Maximum longitudinal endpoint derived from the bounding lines.
    pub fn end(&self) -> f32 {
        let left_max = self.left_spline.last().map_or(f32::NEG_INFINITY, |p| p.1);
        let right_max = self.right_spline.last().map_or(f32::NEG_INFINITY, |p| p.1);
        let max = left_max.max(right_max);
        if max.is_finite() { max } else { 0.0 }
    }
    /// Links a line definition as the bounding left delimiter.
    pub fn left_line_id(self, id: u32) -> Self {
        LaneSurface { left_line_id: Some(id), ..self }
    }
    /// Links a line definition as the bounding right delimiter.
    pub fn right_line_id(self, id: u32) -> Self {
        LaneSurface { right_line_id: Some(id), ..self }
    }
    /// Modifies the Y render elevation plane.
    pub fn ground_offset(self, ground_offset: f32) -> Self {
        LaneSurface { ground_offset: Some(ground_offset), ..self }
    }
}

/// Describes properties of abstract lane delineations fed into the render abstraction.
pub struct LaneLineData {
    /// The spline of (x,y) coordinates.
    pub spline: Vec<(f32, f32)>,
    /// The value of the spline at 0, where the rear axle is. We use this to determine
    /// which lane we are in.
    pub at_zero: f32,
    /// Identifier for this marking geometry.
    pub id: u32,
    /// Physical properties of the drawn indicator line.
    pub line_type: LineType,
    /// Width metric associated with strokes.
    pub line_width: f32,
    /// Rendering tint override.
    pub color: Color,
}
/// Describes properties of lanes bounded by lines.
pub struct LaneData {
    /// Bound geometry corresponding to physical line markings.
    pub left_line_id: u32,
    /// Bound geometry corresponding to physical line markings.
    pub right_line_id: u32,
    /// Tint modifier associated with rendering passes.
    pub color: Color,
    /// Identifier associated with this lane primitive.
    pub id: u32,
}
fn calculate_lane_lines(lane_lines: &[LaneLineData]) -> Vec<LaneBoundary> {
    let mut lines: Vec<LaneBoundary> = vec![];
    for lane_line in lane_lines {
        let line = LaneBoundary {
            spline: lane_line.spline.clone(),
            line_type: lane_line.line_type,
            width: lane_line.line_width,
            color: lane_line.color,
            id: lane_line.id,
            shader: None,
        };
        lines.push(line);
    }
    lines
}
fn calculate_lanes(
    lanes_lines: &[LaneLineData],
    lane_data_list: &[LaneData],
) -> (Vec<LaneSurface>, Option<u32>) {
    let mut all_lanes: Vec<LaneSurface> = vec![];

    // We store our current lane here, if we are in one. We determine the current lane
    // by seeing if we have boundary lines on either side of the ego car (which is
    // positioned laterally at 0.0).
    let mut ego_lane: Option<u32> = None;

    for lane in lane_data_list {
        let find_spline = |id| {
            let line_info = lanes_lines.iter().find(|&l| l.id == id);
            match line_info {
                Some(l) => (l.spline.clone(), l.at_zero),
                None => (vec![], 0.0),
            }
        };
        let (left_spline, left_at_zero) = find_spline(lane.left_line_id);
        let (right_spline, right_at_zero) = find_spline(lane.right_line_id);

        let lane_info = LaneSurface {
            left_spline,
            right_spline,
            color: lane.color,
            shader: None, // Use the default shader
            left_line_id: Some(lane.left_line_id),
            right_line_id: Some(lane.right_line_id),
            id: Some(lane.id),
            ground_offset: None,
        };
        if left_at_zero > 0.0 && right_at_zero < 0.0 {
            ego_lane = Some(lane.id);
        }
        all_lanes.push(lane_info);
    }
    (all_lanes, ego_lane)
}

/// LaneAssignments keeps track of which lane we are in and which lanes are adjacent.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct RoadLanes {
    /// Filtered lanes.
    pub lanes: Vec<LaneSurface>,
    /// Geometric line sequences marking lane delimitations.
    pub lines: Vec<LaneBoundary>,
    /// Aesthetic visual additions drawn over lanes.
    pub lane_decorations: Vec<LaneSurface>,
    /// Lateral projection offset spanning all paths.
    pub line_offset: f32,
    /// The maximum extent calculated forward from the origin.
    pub front_lane_view_range: f32,
    /// The maximum extent calculated backward from the origin.
    pub rear_lane_view_range: f32,
    /// The lane that we're currently in (or None if we aren't in a lane).
    pub ego_lane: Option<u32>,
}
impl RoadLanes {
    /// Aggregates abstract data to compute geometric representations of the road interface.
    pub fn new(
        lane_line_data_list: &[LaneLineData],
        lane_data_list: &[LaneData],
        lane_decor_list: &[LaneData],
        line_offset: f32,
        front_visible_range: f32,
        rear_visible_range: f32,
    ) -> RoadLanes {
        let lines = calculate_lane_lines(lane_line_data_list);
        let (lanes, ego_lane) = calculate_lanes(lane_line_data_list, lane_data_list);
        let (lane_decorations, _) = calculate_lanes(lane_line_data_list, lane_decor_list);
        RoadLanes {
            lanes,
            lines,
            lane_decorations,
            line_offset,
            front_lane_view_range: front_visible_range,
            rear_lane_view_range: rear_visible_range,
            ego_lane,
        }
    }
    /// Constrains the range defining what is passed directly to shaders.
    pub fn lane_view_range(self, range: f32) -> Self {
        RoadLanes { front_lane_view_range: range, ..self }
    }
    /// Overrides sequence collections to form custom visual delimiters.
    pub fn lines(self, lines: Vec<LaneBoundary>, line_offset: f32) -> Self {
        RoadLanes { lines, line_offset, ..self }
    }
    /// Modifies internal surface mapping structs with a bespoke collection.
    pub fn lanes(self, lanes: Vec<LaneSurface>) -> Self {
        RoadLanes { lanes, ..self }
    }
    /// Attaches purely aesthetic geometry bounds.
    pub fn lane_decorations(self, lane_decorations: Vec<LaneSurface>) -> Self {
        RoadLanes { lane_decorations, ..self }
    }
    /// Utility method for seeking a specific definition mapped by its integer handle.
    pub fn find_lane_by_id(&self, maybe_id: Option<u32>) -> Option<LaneSurface> {
        if let Some(id) = maybe_id {
            for lane in &self.lanes {
                if let Some(lane_id) = lane.id
                    && lane_id == id
                {
                    return Some(lane.clone());
                }
            }
        }
        None
    }
    /// Filters bounding definitions ensuring correct left/right connectivity.
    pub fn find_lane_by_right_line_id(&self, maybe_id: Option<u32>) -> Option<LaneSurface> {
        if let Some(id) = maybe_id {
            for lane in &self.lanes {
                if let Some(right_id) = lane.right_line_id
                    && right_id == id
                {
                    return Some(lane.clone());
                }
            }
        }
        None
    }
    /// Filters bounding definitions ensuring correct left/right connectivity.
    pub fn find_lane_by_left_line_id(&self, maybe_id: Option<u32>) -> Option<LaneSurface> {
        if let Some(id) = maybe_id {
            for lane in &self.lanes {
                if let Some(right_id) = lane.left_line_id
                    && right_id == id
                {
                    return Some(lane.clone());
                }
            }
        }
        None
    }
}
