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
    build_gradient_surface_ribbon_vertices, DynamicSplineMesh,
};
use harry_control_api::vehicle_data::{AdasObject, AdasObjectState};
use impress::{Node, View};

/// Y elevation height (in meters) for blindspot warning highlights.
pub const BLINDSPOT_Y_ELEVATION: f32 = 0.0015;
/// Pulse blink frequency (in rad/s) for blindspot warning highlights.
pub const BLINDSPOT_PULSE_FREQUENCY_RAD_S: f32 = 5.0;

/// Feature module managing dynamic blindspot warning highlights (Stage 6).
pub struct BlindspotOverlay {
    /// Dynamic spline mesh for left blindspot highlight wedge.
    pub left_mesh: Option<DynamicSplineMesh>,
    /// Dynamic spline mesh for right blindspot highlight wedge.
    pub right_mesh: Option<DynamicSplineMesh>,
}

impl Default for BlindspotOverlay {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl BlindspotOverlay {
    /// Allocates blindspot mesh resources (Y = 0.0015).
    pub fn new(view_opt: Option<&View>, scene_root_opt: Option<&Node>) -> Self {
        let (left_mesh, right_mesh) = if let (Some(v), Some(r)) = (view_opt, scene_root_opt) {
            let left = DynamicSplineMesh::new(v, 256, 512, BLINDSPOT_Y_ELEVATION).map(|sm| {
                sm.node.set_parent(r);
                sm.node.set_enabled(false);
                sm
            });

            let right = DynamicSplineMesh::new(v, 256, 512, BLINDSPOT_Y_ELEVATION).map(|sm| {
                sm.node.set_parent(r);
                sm.node.set_enabled(false);
                sm
            });

            (left, right)
        } else {
            (None, None)
        };

        Self { left_mesh, right_mesh }
    }

    /// Renders dynamic blindspot warning highlights with legacy pulsing red transparent surface
    /// geometry and soft spatial gradient.
    pub fn render(&mut self, view_opt: Option<&View>, adas_objects: &[AdasObject], elapsed: f32) {
        let mut left_warn = false;
        let mut right_warn = false;
        for obj in adas_objects {
            if obj.state == AdasObjectState::InBlindspotLeft {
                left_warn = true;
            } else if obj.state == AdasObjectState::InBlindspotRight {
                right_warn = true;
            }
        }

        // Pulse intensity between 60% and 100% at 5 rad/s matching legacy calculate_opacity
        let pulse = (elapsed * BLINDSPOT_PULSE_FREQUENCY_RAD_S).sin() * 0.2 + 0.8;
        // Legacy Red: Color::from_u8s(205, 11, 8) with 0.8 max base alpha scaled by pulse
        let warn_color = [0.8039, 0.0431, 0.0313, 0.8 * pulse];

        // Left blindspot surface ribbon wedge (ego side to outer lane side)
        if let (Some(v), Some(ref mut mesh)) = (view_opt, self.left_mesh.as_mut()) {
            if left_warn {
                let (vertices, indices) =
                    build_gradient_surface_ribbon_vertices(1.1, 3.8, -0.18, 4.12, warn_color, 60.0);
                if !vertices.is_empty() {
                    mesh.update(v, &vertices, &indices);
                }
                mesh.node.set_enabled(true);
            } else {
                mesh.node.set_enabled(false);
            }
        }

        // Right blindspot surface ribbon wedge (ego side to outer lane side)
        if let (Some(v), Some(ref mut mesh)) = (view_opt, self.right_mesh.as_mut()) {
            if right_warn {
                let (vertices, indices) = build_gradient_surface_ribbon_vertices(
                    -1.1, -3.8, -0.18, 4.12, warn_color, 60.0,
                );
                if !vertices.is_empty() {
                    mesh.update(v, &vertices, &indices);
                }
                mesh.node.set_enabled(true);
            } else {
                mesh.node.set_enabled(false);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_blindspot_overlay_construction() {
        let mut blindspot = BlindspotOverlay::new(None, None);
        assert!(blindspot.left_mesh.is_none());
        assert!(blindspot.right_mesh.is_none());
        blindspot.render(None, &[], 0.0);
    }
}
