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

use viz_framework::{FillStyle, Frame, Path2D};

use oem_signals_reference::models::adas::LaneSurface;
use viz_macros::ShaderMaterial;

/// Material properties for rendering highlighted lane surfaces.
#[derive(ShaderMaterial, Clone, Debug, PartialEq)]
#[shader(vertex = "shaders/lane_highlight.vert", fragment = "shaders/lane_highlight.frag")]
pub struct LaneHighlightMaterial {
    /// Multiplier for the overall alpha transparency of the highlight.
    pub alpha_factor: f32,
    /// The Z-coordinate distance where the highlight begins to fade in at the front.
    pub fade_start: f32,
    /// The Z-coordinate distance where the highlight finishes fading at the front.
    pub fade_end: f32,
    /// The Z-coordinate distance where the highlight begins to fade out at the rear.
    pub rear_fade_start: f32,
    /// The Z-coordinate distance where the highlight finishes fading out at the rear.
    pub rear_fade_end: f32,
    /// Global opacity multiplier.
    pub opacity: f32,
    /// Saturation adjustment for the highlight color.
    pub saturation_factor: f32,
}

impl Default for LaneHighlightMaterial {
    fn default() -> Self {
        Self {
            alpha_factor: 30.0,
            fade_start: 0.0,
            fade_end: 30.0,
            rear_fade_start: 0.0,
            rear_fade_end: 3.0,
            opacity: 1.0,
            saturation_factor: 1.0,
        }
    }
}

/// Renders a collection of lane surfaces with the specified highlight material.
///
/// Converts the left and right splines of each lane into a `Path2D` and fills it
/// using the provided material settings.
pub fn draw_lanes(
    frame: &mut Frame,
    lanes: &[LaneSurface],
    material: LaneHighlightMaterial,
    z_order: Option<i16>,
) {
    for lane in lanes {
        let left_spline = &lane.left_spline;
        let right_spline = &lane.right_spline;

        let path = Path2D::from_lane_splines(left_spline, right_spline);
        if path.is_empty() {
            continue;
        }

        let ground_offset = if let Some(offset) = lane.ground_offset { -offset } else { 0.0 };

        let mut style = FillStyle::from_material(material.clone())
            .with_color(lane.color)
            .with_elevation(ground_offset + 0.1);

        if let Some(z) = z_order {
            style = style.with_z_order(z);
        }

        frame.fill_path2d(path, style);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use adas_renderer::model;
    #[test]
    fn test_lane_highlight_material_derive() {
        let m1 = LaneHighlightMaterial::default();
        let _uniforms: smallvec::SmallVec<[model::Uniform; 8]> = m1.clone().into();

        let m2 = m1.clone();
        assert_eq!(m1, m2);
        assert_eq!(format!("{:?}", m1), format!("{:?}", m2));
    }
}
