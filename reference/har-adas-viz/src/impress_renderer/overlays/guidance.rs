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

use crate::impress_renderer::spline_mesh::{build_spline_ribbon_vertices, DynamicSplineMesh};
use impress::{Node, View};
use std::time::Duration;
use viz_framework::Spring;

/// Y elevation height (in meters) for guidance path ribbon.
pub const GUIDANCE_Y_ELEVATION: f32 = 0.0018;

/// Feature module managing dynamic lateral control guidance path ribbon (Stage 7).
pub struct GuidancePathOverlay {
    /// Dynamic spline mesh handle for guidance path ribbon.
    pub mesh: Option<DynamicSplineMesh>,
    /// Engaged opacity spring physics state.
    pub engaged_spring: Spring,
    /// Cached turn angle used to skip redundant CPU re-tessellation.
    pub last_turn_angle: Option<f32>,
}

impl Default for GuidancePathOverlay {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl GuidancePathOverlay {
    /// Allocates guidance path mesh resources (Y = 0.0018).
    pub fn new(view_opt: Option<&View>, scene_root_opt: Option<&Node>) -> Self {
        let mesh = if let (Some(v), Some(r)) = (view_opt, scene_root_opt) {
            DynamicSplineMesh::new(v, 512, 1024, GUIDANCE_Y_ELEVATION).map(|sm| {
                sm.node.set_parent(r);
                sm.node.set_enabled(false);
                sm
            })
        } else {
            None
        };

        Self { mesh, engaged_spring: Spring::new(1.0, 100.0, 20.0), last_turn_angle: None }
    }

    /// Sets the target state for guidance path fade-in/fade-out spring.
    pub fn set_engaged(&mut self, engaged: bool) {
        self.engaged_spring.target = if engaged { 1.0 } else { 0.0 };
    }

    /// Renders guidance path ribbon with spring fade and turn angle tessellation caching.
    pub fn render(&mut self, view_opt: Option<&View>, dt_dur: Duration, ego_turn_angle: f32) {
        self.engaged_spring.update(dt_dur);
        let engaged_alpha = self.engaged_spring.value;

        if let (Some(v), Some(ref mut mesh)) = (view_opt, self.mesh.as_mut()) {
            if engaged_alpha > 0.01 {
                let re_tessellate = self.last_turn_angle != Some(ego_turn_angle);
                if re_tessellate {
                    let mut points = Vec::with_capacity(16);
                    for step in 0..16 {
                        let z = 2.0 + (step as f32 * 1.5);
                        let x = (ego_turn_angle.to_radians() * z * 0.1).sin() * z * 0.5;
                        points.push((x, z));
                    }
                    let color = [0.1, 0.6, 1.0, 0.6 * engaged_alpha];
                    let (vertices, indices) = build_spline_ribbon_vertices(
                        &points,
                        0.6,
                        color,
                        &harry_control_api::vehicle_data::AdasLineType::Solid,
                        0.0,
                        60.0,
                    );
                    if !vertices.is_empty() {
                        mesh.update(v, &vertices, &indices);
                    }
                    self.last_turn_angle = Some(ego_turn_angle);
                }
                mesh.node.set_enabled(true);
            } else {
                mesh.node.set_enabled(false);
                self.last_turn_angle = None;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_guidance_path_overlay_construction() {
        let mut guidance = GuidancePathOverlay::new(None, None);
        assert!(guidance.mesh.is_none());
        guidance.render(None, Duration::from_millis(16), 15.0);
    }
}
