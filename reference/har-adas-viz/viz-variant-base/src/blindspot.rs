// Copyright (C) 2026 The Android Open Source Project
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
use oem_signals_reference::models::adas::{LaneSurface, RoadLanes};
use oem_signals_reference::models::core::{BlindspotState, Blindspots};
use viz_framework::Color;
use viz_macros::ShaderMaterial;

/// Material properties for rendering blindspot warning areas.
#[derive(ShaderMaterial, Clone, Debug, PartialEq)]
#[shader(
    vertex = "shaders/blindspot.vert",
    fragment = "shaders/blindspot.frag",
    double_sided = false
)]
pub struct BlindspotMaterial {
    /// The minimum X bound of the geometric area.
    pub min_x: f32,
    /// The maximum X bound of the geometric area.
    pub max_x: f32,
    /// The minimum Z bound of the geometric area.
    pub min_z: f32,
    /// The maximum Z bound of the geometric area.
    pub max_z: f32,
    /// The opacity level of the rendered blindspot.
    pub opacity: f32,
    /// The saturation factor to apply to the blindspot color.
    pub saturation_factor: f32,
}

impl Default for BlindspotMaterial {
    fn default() -> Self {
        Self {
            min_x: -10.0,
            max_x: 10.0,
            min_z: -10.0,
            max_z: 10.0,
            opacity: 1.0,
            saturation_factor: 1.0,
        }
    }
}

/// Represents the spatial boundaries of a single blindspot calculation region.
pub struct BlindspotLimits {
    /// The minimum X coordinate encountered.
    pub min_x: f32,
    /// The maximum X coordinate encountered.
    pub max_x: f32,
    /// The minimum Z coordinate encountered.
    pub min_z: f32,
    /// The maximum Z coordinate encountered.
    pub max_z: f32,
}

impl Default for BlindspotLimits {
    fn default() -> Self {
        BlindspotLimits { min_x: f32::MAX, max_x: f32::MIN, min_z: f32::MAX, max_z: f32::MIN }
    }
}

/// Evaluates blindspot state and renders warning visuals to the frame if appropriate.
///
/// This function uses the `road_lanes` to determine the geometry of the adjacent
/// lanes, building the shape of the blindspots based on the `blindspots` configuration.
/// The `time_elapsed` drives any pulsing or animation effects.
pub fn draw_blindspots(
    frame: &mut viz_framework::Frame,
    blindspots: &Blindspots,
    road_lanes: &RoadLanes,
    time_elapsed: f32,
) {
    if blindspots.left != BlindspotState::Warn && blindspots.right != BlindspotState::Warn {
        return;
    }

    let (opacity_left, opacity_right) = calculate_opacity(blindspots, time_elapsed);

    let ego_lane_info = road_lanes.find_lane_by_id(road_lanes.ego_lane);
    let (left_lane_info, right_lane_info) = if let Some(ego_lane) = ego_lane_info {
        (
            road_lanes.find_lane_by_right_line_id(ego_lane.left_line_id),
            road_lanes.find_lane_by_left_line_id(ego_lane.right_line_id),
        )
    } else {
        (None, None)
    };

    let left_path_data =
        build_lane_points(left_lane_info.as_ref(), true, blindspots.front_z, blindspots.back_z);
    let right_path_data =
        build_lane_points(right_lane_info.as_ref(), false, blindspots.front_z, blindspots.back_z);

    let get_color = |blindspot_state: &BlindspotState| match blindspot_state {
        BlindspotState::Normal(color) => *color,
        BlindspotState::Warn => Color::from_u8s(205, 11, 8, 255),
        BlindspotState::Custom(_, color) => *color,
    };

    let left_color = get_color(&blindspots.left);
    let right_color = get_color(&blindspots.right);

    let left_shader = if let BlindspotState::Custom(shader, _) = &blindspots.left {
        Some(shader.clone())
    } else {
        None
    };
    let right_shader = if let BlindspotState::Custom(shader, _) = &blindspots.right {
        Some(shader.clone())
    } else {
        None
    };

    let draw_side = |frame: &mut viz_framework::Frame,
                     path_data: (
        smallvec::SmallVec<[(f32, f32); 16]>,
        smallvec::SmallVec<[(f32, f32); 16]>,
    ),
                     custom_shader: Option<model::Shader>,
                     color: Color,
                     opacity: f32| {
        let (left_spline, right_spline) = path_data;
        if left_spline.is_empty() || right_spline.is_empty() {
            return;
        }

        let left_spline_offset: smallvec::SmallVec<[(f32, f32); 16]> =
            left_spline.iter().map(|p| (p.0 - 0.3, p.1)).collect();
        let right_spline_offset: smallvec::SmallVec<[(f32, f32); 16]> =
            right_spline.iter().map(|p| (p.0 + 0.3, p.1)).collect();
        let path2d =
            viz_framework::Path2D::from_lane_splines(&left_spline_offset, &right_spline_offset);

        let mut limits = BlindspotLimits::default();
        for p in &path2d.points {
            limits.min_x = limits.min_x.min(p.x);
            limits.max_x = limits.max_x.max(p.x);
            limits.min_z = limits.min_z.min(p.y);
            limits.max_z = limits.max_z.max(p.y);
        }

        let material = BlindspotMaterial {
            saturation_factor: 1.0,
            opacity,
            min_x: limits.min_x,
            max_x: limits.max_x,
            min_z: limits.min_z,
            max_z: limits.max_z,
        };

        let mut style = viz_framework::FillStyle::from_material(material).with_color(color);

        if let Some(shader) = custom_shader {
            style.shader = shader;
        }

        frame.fill_path2d(path2d, style);
    };

    draw_side(frame, left_path_data, left_shader, left_color, opacity_left);
    draw_side(frame, right_path_data, right_shader, right_color, opacity_right);
}

fn calculate_opacity(blindspots: &Blindspots, time_elapsed: f32) -> (f32, f32) {
    let mut opacity_left = 0.0;
    if blindspots.left == BlindspotState::Warn {
        opacity_left = (time_elapsed * 5.0).sin() * 0.2 + 0.8;
    }
    let mut opacity_right = 0.0;
    if blindspots.right == BlindspotState::Warn {
        opacity_right = (time_elapsed * 5.0).sin() * 0.2 + 0.8;
    }

    (opacity_left, opacity_right)
}

fn linear_sample(spline: &[(f32, f32)], z: f32) -> Option<(f32, f32)> {
    if spline.is_empty() {
        return None;
    }
    if spline.len() == 1 {
        return Some(spline[0]);
    }

    for i in 0..spline.len() - 1 {
        let p1 = spline[i];
        let p2 = spline[i + 1];

        if z >= p1.1 && z <= p2.1 {
            let t = (z - p1.1) / (p2.1 - p1.1);
            let x = p1.0 + (p2.0 - p1.0) * t;
            return Some((x, z));
        }
    }

    if z < spline[0].1 {
        return linear_extrapolate(spline[0], spline[1], z);
    }
    let last = spline.len() - 1;
    linear_extrapolate(spline[last - 1], spline[last], z)
}

fn linear_extrapolate(p1: (f32, f32), p2: (f32, f32), z: f32) -> Option<(f32, f32)> {
    let dz = p2.1 - p1.1;
    if dz == 0.0 {
        return Some((p2.0, z));
    }
    let t = (z - p2.1) / dz;
    Some((p2.0 + (p2.0 - p1.0) * t, z))
}

fn build_lane_points(
    lane_opt: Option<&LaneSurface>,
    is_left: bool,
    front_z: f32,
    back_z: f32,
) -> (smallvec::SmallVec<[(f32, f32); 16]>, smallvec::SmallVec<[(f32, f32); 16]>) {
    if let Some(lane) = lane_opt {
        let left_spline = &lane.left_spline;
        let right_spline = &lane.right_spline;
        let mut left_points = smallvec::SmallVec::new();
        let mut right_points = smallvec::SmallVec::new();

        if let Some(p) = linear_sample(left_spline, back_z) {
            left_points.push(p);
        }
        if let Some(p) = linear_sample(right_spline, back_z) {
            right_points.push(p);
        }

        for i in 0..left_spline.len() {
            let z = left_spline[i].1;
            if z > back_z && z < front_z {
                left_points.push(left_spline[i]);
            }
        }
        for i in 0..right_spline.len() {
            let z = right_spline[i].1;
            if z > back_z && z < front_z {
                right_points.push(right_spline[i]);
            }
        }

        if let Some(p) = linear_sample(left_spline, front_z) {
            left_points.push(p);
        }
        if let Some(p) = linear_sample(right_spline, front_z) {
            right_points.push(p);
        }

        (left_points, right_points)
    } else {
        let mut left_points = smallvec::SmallVec::new();
        let mut right_points = smallvec::SmallVec::new();
        let offset = if is_left { 2.0 } else { -2.0 };
        left_points.push((offset + 1.5, back_z));
        right_points.push((offset - 1.5, back_z));

        left_points.push((offset + 1.5, front_z));
        right_points.push((offset - 1.5, front_z));

        (left_points, right_points)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_blindspot_material_derive() {
        let m1 = BlindspotMaterial::default();
        let m2 = m1.clone();
        assert_eq!(m1, m2);
        assert_eq!(format!("{:?}", m1), format!("{:?}", m2));

        let l1 = BlindspotLimits::default();
        assert_eq!(l1.min_x, f32::MAX);
    }
}
