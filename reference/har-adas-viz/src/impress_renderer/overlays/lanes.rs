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

use crate::impress_renderer::spline_mesh::{
    build_spline_ribbon_vertices, build_surface_ribbon_vertices, DynamicSplineMesh,
};
use harry_control_api::vehicle_data::{AdasLaneSurface, AdasSpline};
use impress::{Node, View};
use std::time::Duration;
use viz_framework::Spring;

/// Maximum pooled dynamic spline boundary meshes.
pub const MAX_SPLINE_POOL_SIZE: usize = 8;
/// Maximum pooled dynamic surface highlight meshes.
pub const MAX_SURFACE_POOL_SIZE: usize = 4;
/// Y elevation height (in meters) for lane boundary lines to prevent Z-fighting.
pub const SPLINE_Y_ELEVATION: f32 = 0.002;
/// Y elevation height (in meters) for lane surface highlight ribbons.
pub const SURFACE_Y_ELEVATION: f32 = 0.001;

/// Feature module managing dynamic lane boundary lines and lane surface highlights.
pub struct LaneBoundaryOverlay {
    /// Active dynamic spline boundary mesh pool.
    pub spline_meshes: Vec<DynamicSplineMesh>,
    /// Active dynamic surface highlight mesh pool.
    pub surface_meshes: Vec<DynamicSplineMesh>,
    /// Active telemetry spline data.
    pub adas_splines: Vec<AdasSpline>,
    /// Active telemetry lane surface data.
    pub lane_surfaces: Vec<AdasLaneSurface>,
    /// Opacity fade spring physics state.
    pub opacity_spring: Spring,
}

impl Default for LaneBoundaryOverlay {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl LaneBoundaryOverlay {
    /// Allocates lane boundary spline and surface mesh pools.
    pub fn new(view_opt: Option<&View>, scene_root_opt: Option<&Node>) -> Self {
        let (spline_meshes, surface_meshes) = if let (Some(v), Some(r)) = (view_opt, scene_root_opt)
        {
            let mut splines = Vec::new();
            for _ in 0..MAX_SPLINE_POOL_SIZE {
                if let Some(sm) = DynamicSplineMesh::new(v, 512, 1024, SPLINE_Y_ELEVATION) {
                    sm.node.set_parent(r);
                    splines.push(sm);
                }
            }

            let mut surfaces = Vec::new();
            for _ in 0..MAX_SURFACE_POOL_SIZE {
                if let Some(sf) = DynamicSplineMesh::new(v, 512, 1024, SURFACE_Y_ELEVATION) {
                    sf.node.set_parent(r);
                    surfaces.push(sf);
                }
            }

            (splines, surfaces)
        } else {
            (Vec::new(), Vec::new())
        };

        let default_left_spline = AdasSpline {
            id: 1,
            semantic_tag: "LeftLane".to_string(),
            state: harry_control_api::vehicle_data::AdasSplineState::Normal,
            line_type: harry_control_api::vehicle_data::AdasLineType::Solid,
            points: vec![
                (-2.0, 0.0),
                (-2.0, 10.0),
                (-2.0, 20.0),
                (-2.0, 30.0),
                (-2.0, 40.0),
                (-2.0, 50.0),
            ],
            width: 0.2,
        };

        let default_right_spline = AdasSpline {
            id: 2,
            semantic_tag: "RightLane".to_string(),
            state: harry_control_api::vehicle_data::AdasSplineState::Normal,
            line_type: harry_control_api::vehicle_data::AdasLineType::Solid,
            points: vec![
                (2.0, 0.0),
                (2.0, 10.0),
                (2.0, 20.0),
                (2.0, 30.0),
                (2.0, 40.0),
                (2.0, 50.0),
            ],
            width: 0.2,
        };

        Self {
            spline_meshes,
            surface_meshes,
            adas_splines: vec![default_left_spline, default_right_spline],
            lane_surfaces: Vec::new(),
            opacity_spring: Spring::new(1.0, 100.0, 20.0),
        }
    }

    /// Renders dynamic lane boundary lines and lane surface highlight ribbons.
    pub fn render(&mut self, view_opt: Option<&View>, dt_dur: Duration, dash_offset: f32) {
        self.opacity_spring.update(dt_dur);

        if let Some(v) = view_opt {
            let opacity = self.opacity_spring.value;

            // 1. Render dynamic lane boundary lines
            for (idx, spline_mesh) in self.spline_meshes.iter_mut().enumerate() {
                if idx < self.adas_splines.len() {
                    let spline = &self.adas_splines[idx];
                    use harry_control_api::vehicle_data::AdasSplineState;
                    let color = match spline.state {
                        AdasSplineState::Warning => [1.0, 0.0, 0.0, opacity],
                        AdasSplineState::Active => [0.0, 0.65, 1.0, opacity],
                        AdasSplineState::Normal => match spline.semantic_tag.as_str() {
                            "LaneBoundaryLeft" | "LaneBoundaryRight" => [0.8, 0.8, 0.8, opacity],
                            _ => [0.7, 0.7, 0.7, 0.3 * opacity],
                        },
                    };
                    let (vertices, indices) = build_spline_ribbon_vertices(
                        &spline.points,
                        spline.width,
                        color,
                        &spline.line_type,
                        dash_offset,
                        60.0,
                    );
                    if !vertices.is_empty() {
                        spline_mesh.update(v, &vertices, &indices);
                    }
                    spline_mesh.node.set_enabled(true);
                } else {
                    spline_mesh.node.set_enabled(false);
                }
            }

            // 2. Render dynamic lane surface highlight fills
            for (idx, surface_mesh) in self.surface_meshes.iter_mut().enumerate() {
                if idx < self.lane_surfaces.len() {
                    let surface = &self.lane_surfaces[idx];
                    let color = [0.0, 0.5, 0.9, 0.10 * self.opacity_spring.value];
                    let (vertices, indices) = build_surface_ribbon_vertices(
                        &surface.left_points,
                        &surface.right_points,
                        color,
                        60.0,
                    );
                    if !vertices.is_empty() {
                        surface_mesh.update(v, &vertices, &indices);
                    }
                    surface_mesh.node.set_enabled(true);
                } else {
                    surface_mesh.node.set_enabled(false);
                }
            }
        }
    }
}
