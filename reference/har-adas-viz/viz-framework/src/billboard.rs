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

use glam::{Mat4, Vec2, Vec3};

/// Determines how the billboard is oriented relative to the viewing camera.
#[derive(Clone, Debug, PartialEq)]
pub enum Alignment {
    /// The billboard constantly rotates to face the viewer.
    CameraFacing,
    /// The billboard maintains its original coordinate axis orientation.
    AxisAligned,
}

/// Extents and visuals dictating how the 2D billboard sprite is rendered.
#[derive(Clone, Debug, PartialEq)]
pub struct BillboardStyle {
    /// Name or URI of the texture asset to apply.
    pub texture: String, // Eventually AssetId
    /// 2D dimensions of the billboard in world space.
    pub size: Vec2,
    /// Tint color to multiply over the texture.
    pub color: crate::Color,
    /// Type of camera alignment applied on update.
    pub alignment: Alignment,
}

impl Default for BillboardStyle {
    fn default() -> Self {
        Self {
            texture: String::new(),
            size: Vec2::new(1.0, 1.0),
            color: crate::Color::WHITE,
            alignment: Alignment::CameraFacing,
        }
    }
}

/// A 2D sprite suspended at a 3D coordinate point.
pub struct Billboard {
    /// The 3D world space coordinate for the center of the billboard.
    pub position: Vec3,
    /// Visual and layout options.
    pub style: BillboardStyle,
}

impl Billboard {
    /// Creates a new Billboard located at `position` using the supplied `style`.
    pub fn new(position: Vec3, style: BillboardStyle) -> Self {
        Self { position, style }
    }

    /// Calculate the model matrix for this billboard
    pub fn calculate_matrix(&self, camera_pos: Vec3) -> Mat4 {
        match self.style.alignment {
            Alignment::CameraFacing => {
                let forward = (camera_pos - self.position).normalize();
                // Simple camera facing logic, assuming Y is up
                let up = Vec3::new(0.0, 1.0, 0.0);
                let right = up.cross(forward).normalize();
                let actual_up = forward.cross(right);

                let rot = Mat4::from_cols(
                    right.extend(0.0),
                    actual_up.extend(0.0),
                    forward.extend(0.0),
                    Vec3::ZERO.extend(1.0),
                );

                let trans = Mat4::from_translation(self.position);
                let scale = Mat4::from_scale(Vec3::new(self.style.size.x, self.style.size.y, 1.0));

                trans * rot * scale
            }
            Alignment::AxisAligned => {
                let trans = Mat4::from_translation(self.position);
                let scale = Mat4::from_scale(Vec3::new(self.style.size.x, self.style.size.y, 1.0));
                trans * scale
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Mat4;

    #[test]
    fn test_billboard_matrix_axis_aligned() {
        let b = Billboard::new(
            Vec3::new(1.0, 2.0, 3.0),
            BillboardStyle {
                size: Vec2::new(2.0, 4.0),
                alignment: Alignment::AxisAligned,
                ..Default::default()
            },
        );
        let mat = b.calculate_matrix(Vec3::new(0.0, 0.0, 0.0));

        let expected = Mat4::from_cols_array(&[
            2.0, 0.0, 0.0, 0.0, 0.0, 4.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 1.0, 2.0, 3.0, 1.0,
        ]);
        assert_eq!(mat, expected);
    }

    #[test]
    fn test_billboard_matrix_camera_facing() {
        let b = Billboard::new(
            Vec3::new(0.0, 0.0, 0.0),
            BillboardStyle {
                size: Vec2::new(1.0, 1.0),
                alignment: Alignment::CameraFacing,
                ..Default::default()
            },
        );
        let cam_pos = Vec3::new(0.0, 0.0, 5.0);
        let mat = b.calculate_matrix(cam_pos);

        let expected = Mat4::from_cols_array(&[
            1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0,
        ]);
        assert_eq!(mat, expected);
    }
}
