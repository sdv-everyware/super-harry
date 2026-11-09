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

use viz_framework::Color;
use viz_macros::ShaderMaterial;

/// Shader material configuring the base visual properties of the lateral control indicator.
#[derive(ShaderMaterial, Clone, Debug, PartialEq)]
#[shader(
    vertex = "shaders/lateralcontrolindicator.vert",
    fragment = "shaders/lateralcontrolindicator.frag",
    blend = false
)]
pub struct LateralControlIndicatorMaterial {
    /// The primary color factor applied by the shader.
    pub base_color_factor: Color,
}

impl Default for LateralControlIndicatorMaterial {
    fn default() -> Self {
        Self { base_color_factor: Color::WHITE }
    }
}

/// Settings configuring the visuals of lateral control indicators.
#[derive(Clone, Debug, PartialEq)]
pub struct LateralControlIndicatorSettings {
    /// The color used to render the indicators.
    pub color: Color,
    /// Indicates whether the indicators should be rendered or not.
    pub show: bool,
    /// Optional alpha mark for additional visual effects (e.g. fading).
    pub alpha_mark: Option<u8>,
}

impl Default for LateralControlIndicatorSettings {
    fn default() -> Self {
        Self { color: Color::WHITE, show: false, alpha_mark: None }
    }
}

impl LateralControlIndicatorSettings {
    /// Constructs a new `LateralControlIndicatorSettings`.
    pub fn new(
        color: &Color,
        visible: bool,
        alpha_mark: Option<u8>,
    ) -> LateralControlIndicatorSettings {
        LateralControlIndicatorSettings { color: *color, show: visible, alpha_mark }
    }
}

/// Renders the lateral control indicators to the frame.
///
/// If `settings.show` is true, this draws the chevrons/geometric indicators
/// on the left and right sides of the ego vehicle to represent lateral
/// control system status.
pub fn draw_lateral_control_indicators(
    frame: &mut viz_framework::Frame,
    settings: &LateralControlIndicatorSettings,
) {
    if !settings.show {
        return;
    }

    let color = settings.color;

    let draw_side = |frame: &mut viz_framework::Frame, left: bool| {
        let mut start = (-2.45, 4.5);
        let mut end = (-2.45, 1.5);
        let mut apex = (-1.45, 3.0);
        if left {
            start = (2.45, 4.5);
            end = (2.45, 1.5);
            apex = (1.45, 3.0);
        }

        let points = vec![
            glam::Vec2::new(start.0, start.1),
            glam::Vec2::new(apex.0, apex.1),
            glam::Vec2::new(end.0, end.1),
        ];

        let path = viz_framework::Path2D::new(points, true);

        let material = LateralControlIndicatorMaterial { base_color_factor: color };

        let style = viz_framework::FillStyle::from_material(material)
            .with_color(Color::WHITE)
            .with_elevation(-0.5);

        frame.fill_path2d(path, style);
    };

    draw_side(frame, true);
    draw_side(frame, false);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn test_lateral_control_indicator_material_derive() {
        let m1 = LateralControlIndicatorMaterial::default();
        let m2 = m1.clone();
        assert_eq!(m1, m2);
        assert_eq!(format!("{:?}", m1), format!("{:?}", m2));

        let s1 = LateralControlIndicatorSettings::new(&Color::WHITE, true, None);
        assert!(s1.show);
    }
}
