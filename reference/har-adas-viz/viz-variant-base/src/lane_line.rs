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

use oem_signals_reference::models::adas::{LaneBoundary, LineType};
use viz_framework::{Frame, Path2D, StrokeStyle};
use viz_macros::ShaderMaterial;

/// Material properties for rendering lane lines and boundaries.
#[derive(ShaderMaterial, Clone, Debug, PartialEq)]
#[shader(vertex = "shaders/lane_line.vert", fragment = "shaders/lane_line.frag")]
pub struct LaneLineMaterial {
    /// The alpha threshold for discarding pixels.
    pub alpha_cutoff: f32,
    /// Saturation adjustment for the lane line color.
    pub saturation_factor: f32,
    /// Global opacity multiplier.
    pub opacity: f32,
    /// The Z-coordinate distance where the line begins to fade out at the rear.
    pub rear_fade_start: f32,
    /// The Z-coordinate distance where the line finishes fading out at the rear.
    pub rear_fade_end: f32,
}

impl Default for LaneLineMaterial {
    fn default() -> Self {
        Self {
            alpha_cutoff: 60.0,
            saturation_factor: 1.0,
            opacity: 1.0,
            rear_fade_start: 0.0,
            rear_fade_end: 3.0,
        }
    }
}

/// Renders a collection of lane boundary lines using the specified material.
///
/// Converts each `LaneBoundary` spline into a stroked `Path2D`. Supports standard
/// solid lines as well as dashed lines and botts dots, correctly applying double
/// solid offsets and dash patterns where applicable.
pub fn draw_lane_lines(
    frame: &mut Frame,
    splines: &[LaneBoundary],
    line_offset: f32,
    material: LaneLineMaterial,
) {
    for line in splines {
        let spline = &line.spline;
        if spline.is_empty() {
            continue;
        }

        let mut dash_pattern = None;

        if let LineType::Dashed(dash_len) = line.line_type {
            dash_pattern = Some(smallvec::smallvec![dash_len as f32, dash_len as f32]);
        } else if line.line_type == LineType::BottsDots {
            dash_pattern = Some(smallvec::smallvec![0.5, 4.5]);
        }

        let mut line_width = line.width;
        let mut x_offset = 0.0;
        if let LineType::DoubleSolid = line.line_type {
            line_width /= 3.0;
            x_offset = line.width / 3.0;
        }

        let draw_subpaths = |frame: &mut Frame, x_off: f32| {
            let path = Path2D::from_spline_with_offset(spline, x_off, 0.0);

            let mut style = StrokeStyle::from_material(material.clone())
                .with_width(line_width)
                .with_color(line.color);

            if let Some(pattern) = &dash_pattern {
                style = style.with_dash_pattern(pattern.clone()).with_dash_offset(line_offset);
            }

            frame.stroke_path2d(path, style);
        };

        draw_subpaths(frame, x_offset);

        if let LineType::DoubleSolid = line.line_type {
            let second_x_offset = -line.width / 3.0;
            draw_subpaths(frame, second_x_offset);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_lane_line_material_derive() {
        let m1 = LaneLineMaterial::default();
        let m2 = m1.clone();
        assert_eq!(m1, m2);
        assert_eq!(format!("{:?}", m1), format!("{:?}", m2));
    }
}
