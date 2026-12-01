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

use impress::{Float3, Node};
use std::time::Duration;
use viz_framework::Spring;

/// Default reference EGO vehicle bounding box length (in meters).
pub const DEFAULT_EGO_CAR_LENGTH: f32 = 4.0;
/// Default reference EGO vehicle bounding box height (in meters).
pub const DEFAULT_EGO_CAR_HEIGHT: f32 = 1.7;

/// Manages camera spring physics positioning and look-at target interpolation.
pub struct CameraController {
    /// Spring physics state for camera eye position X.
    pub eye_x: Spring,
    /// Spring physics state for camera eye position Y.
    pub eye_y: Spring,
    /// Spring physics state for camera eye position Z.
    pub eye_z: Spring,
    /// Spring physics state for camera look-at target X.
    pub at_x: Spring,
    /// Spring physics state for camera look-at target Y.
    pub at_y: Spring,
    /// Spring physics state for camera look-at target Z.
    pub at_z: Spring,
}

impl Default for CameraController {
    fn default() -> Self {
        Self::new()
    }
}

impl CameraController {
    /// Creates a `CameraController` scaled for specific vehicle dimensions.
    pub fn from_vehicle_dimensions(car_length: f32, car_height: f32) -> Self {
        Self {
            eye_x: Spring::new(0.0, 100.0, 20.0),
            eye_y: Spring::new(car_height * 2.0, 100.0, 20.0),
            eye_z: Spring::new(-car_length * 0.8, 100.0, 20.0),
            at_x: Spring::new(0.0, 100.0, 20.0),
            at_y: Spring::new(car_height * 0.75, 100.0, 20.0),
            at_z: Spring::new(car_length * 1.2, 100.0, 20.0),
        }
    }

    /// Creates a default `CameraController` with standard ADAS reference vehicle spring constants.
    pub fn new() -> Self {
        Self::from_vehicle_dimensions(DEFAULT_EGO_CAR_LENGTH, DEFAULT_EGO_CAR_HEIGHT)
    }

    /// Snaps all camera spring values directly to their target positions.
    pub fn snap_to_targets(&mut self) {
        self.eye_x.value = self.eye_x.target;
        self.eye_y.value = self.eye_y.target;
        self.eye_z.value = self.eye_z.target;
        self.at_x.value = self.at_x.target;
        self.at_y.value = self.at_y.target;
        self.at_z.value = self.at_z.target;
    }

    /// Advances spring physics by `dt_dur` and updates camera node transform.
    pub fn update(&mut self, dt_dur: Duration, camera_node: Option<&Node>) {
        self.eye_x.update(dt_dur);
        self.eye_y.update(dt_dur);
        self.eye_z.update(dt_dur);
        self.at_x.update(dt_dur);
        self.at_y.update(dt_dur);
        self.at_z.update(dt_dur);

        if let Some(cam_node) = camera_node {
            let eye = glam::Vec3::new(self.eye_x.value, self.eye_y.value, self.eye_z.value);
            let at = glam::Vec3::new(self.at_x.value, self.at_y.value, self.at_z.value);

            cam_node.set_local_position(Float3 { x: eye.x, y: eye.y, z: eye.z });

            if (eye - at).length_squared() > 0.001 {
                let view_matrix = glam::Mat4::look_at_rh(eye, at, glam::Vec3::Y);
                let transform_matrix = view_matrix.inverse();
                let (_, rot, _) = transform_matrix.to_scale_rotation_translation();
                cam_node.set_local_rotation(impress::glam_to_quat(rot));

                static COUNTER: std::sync::atomic::AtomicUsize =
                    std::sync::atomic::AtomicUsize::new(0);
                if COUNTER.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 60 == 0 {
                    log::trace!(
                        "[DIAGNOSTIC] Camera pos: ({:.2}, {:.2}, {:.2}), look_at: \
                        ({:.2}, {:.2}, {:.2}), rot_quat: ({:.3}, {:.3}, {:.3}, {:.3})",
                        eye.x,
                        eye.y,
                        eye.z,
                        at.x,
                        at.y,
                        at.z,
                        rot.x,
                        rot.y,
                        rot.z,
                        rot.w
                    );
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_camera_controller_spring_stepping() {
        let mut cam = CameraController::new();
        cam.eye_x.set_target(10.0);
        cam.update(Duration::from_millis(16), None);
        assert!((cam.eye_x.value - 0.0).abs() > 0.0001);
    }
}
