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

use glam::{Mat4, Quat, Vec3};

/// A declarative specification for a camera, which can be manipulated to produce a compiled
/// `Camera`
pub struct CameraSpec {
    y_fov: f32,
    aspect_ratio: f32,
    target: Vec3,
    position: Vec3,
    up: Vec3,
    x_rot: f32,
    y_rot: f32,
    zoom: f32,
}
impl CameraSpec {
    /// Create a new `CameraSpec` with the given aspect ratio.
    pub fn new(aspect_ratio: f32) -> CameraSpec {
        CameraSpec {
            y_fov: 45.0,
            aspect_ratio,
            target: Vec3::new(0.0, 0.0, 0.0),
            position: Vec3::new(1.0, 1.0, 1.0),
            up: Vec3::new(0.0, 1.0, 0.0),
            x_rot: 0.0,
            y_rot: 0.0,
            zoom: 1.0,
        }
    }
    /// Set the camera's eye position.
    pub fn set_pos(&mut self, pos: &[f32; 3]) {
        self.position = Vec3::from_slice(pos);
    }
    /// Set the camera's look-at target position.
    pub fn set_target(&mut self, target: &[f32; 3]) {
        self.target = Vec3::from_slice(target);
    }
    /// Set the aspect ratio (width / height) of the camera's viewport.
    pub fn set_aspect_ratio(&mut self, aspect_ratio: f32) {
        self.aspect_ratio = aspect_ratio;
    }
    /// Set the field-of-view in degrees on the y-axis. This defaults to 45deg.
    pub fn set_y_fov(&mut self, y_fov: f32) {
        self.y_fov = y_fov;
    }
    /// Automatically position and zoom the camera so that the given bounds fit exactly into the
    /// view.
    pub fn fit_view_to_bounds(&mut self, min: &[f32; 3], max: &[f32; 3]) {
        let min = Vec3::from_slice(min);
        let max = Vec3::from_slice(max);
        self.fit_camera_target_to_extents(&min, &max);
        self.fit_zoom_to_extents(&min, &max);
        self.update_position();
    }
    /// Rotate the camera around its target by the provided amounts on the x and y axes.
    pub fn rotate(&mut self, x: f32, y: f32) {
        let rotate_speed = 0.01;
        self.x_rot += x * rotate_speed;
        self.y_rot += y * rotate_speed;
        self.update_position();
    }
    fn fit_camera_target_to_extents(&mut self, min: &Vec3, max: &Vec3) {
        self.target = (*min + *max) / 2.0;
    }
    fn fit_zoom_to_extents(&mut self, min: &Vec3, max: &Vec3) {
        let max_axis_length = (max.x - min.x).max(max.y - min.y);
        self.zoom = self.get_fitting_zoom(max_axis_length);
    }
    fn get_fitting_zoom(&self, axis_length: f32) -> f32 {
        let y_fov = self.y_fov;
        let x_fov = y_fov * self.aspect_ratio;
        let y_zoom = axis_length / 2.0 / (y_fov / 2.0).to_radians().tan();
        let x_zoom = axis_length / 2.0 / (x_fov / 2.0).to_radians().tan();

        y_zoom.max(x_zoom)
    }
    fn update_position(&mut self) {
        let y_rot = Quat::from_rotation_y(-self.y_rot);
        let x_rot = Quat::from_rotation_x(-self.x_rot);
        let local_rotation = y_rot * x_rot * Vec3::new(0.0, 0.0, 1.0);

        self.position = Vec3::new(
            local_rotation.x * self.zoom + self.target.x,
            local_rotation.y * self.zoom + self.target.y,
            local_rotation.z * self.zoom + self.target.z,
        );
    }
    /// Bake the specification into a fast, math-ready `Camera` used for rendering.
    pub fn into_camera(&self) -> Camera {
        let z_near = 0.01;
        let z_far = 10000.0;

        let projection_matrix =
            Mat4::perspective_rh_gl(self.y_fov.to_radians(), self.aspect_ratio, z_near, z_far);
        let view_matrix = Mat4::look_at_rh(self.position, self.target, self.up);

        Camera { position: self.position, view_matrix, projection_matrix }
    }
    /// Modify the zoom level of the camera by the provided amount.
    pub fn zoom(&mut self, amount: f32) {
        self.zoom += amount;
        self.update_position();
    }
}

/// A baked camera configuration containing pre-computed matrices.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Camera {
    /// World-space position of the camera's eye.
    pub position: Vec3,
    /// Viewing matrix derived from position, target, and up-vector.
    pub view_matrix: Mat4,
    /// Projection matrix derived from field of view and aspect ratio.
    pub projection_matrix: Mat4,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_setters() {
        let mut spec = CameraSpec::new(1.0);
        spec.set_pos(&[2.0, 3.0, 4.0]);
        spec.set_target(&[5.0, 6.0, 7.0]);
        spec.set_aspect_ratio(2.0);
        spec.set_y_fov(90.0);

        let cam = spec.into_camera();
        assert_eq!(cam.position, Vec3::new(2.0, 3.0, 4.0));
    }

    #[test]
    fn test_camera_manipulation() {
        let mut spec = CameraSpec::new(1.0);
        spec.rotate(1.0, 1.0);
        spec.zoom(2.0);
        spec.fit_view_to_bounds(&[-1.0, -1.0, -1.0], &[1.0, 1.0, 1.0]);
        let cam = spec.into_camera();

        // Ensure some properties are within reasonable bounds
        assert!(cam.position.length() > 0.0);
    }
}
