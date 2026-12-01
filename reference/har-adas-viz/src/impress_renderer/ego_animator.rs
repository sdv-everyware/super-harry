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

use impress::{glam_to_quat, Float4, Material, Node, Quat};
use std::time::Duration;
use viz_variant_base::EgoCustomizations;

/// Converts Euler angles (yaw around Y, pitch around X, roll around Z in radians)
/// to an Impress quaternion.
pub fn quat_from_euler(yaw: f32, pitch: f32, roll: f32) -> Quat {
    glam_to_quat(glam::Quat::from_euler(glam::EulerRot::YXZ, yaw, pitch, roll))
}

/// Default EGO vehicle tire radius (in meters) for converting linear speed to wheel rotation.
/// TODO: Query wheel radius dynamically from model metadata when available.
pub const DEFAULT_EGO_WHEEL_RADIUS_METERS: f32 = 0.35;

/// Maximum physical yaw opening angle (in degrees) for doors at full opening factor (1.0).
pub const MAX_DOOR_OPEN_ANGLE_DEG: f32 = 60.0;

/// Flasher blink frequency (in Hz) for turn indicator lights.
pub const FLASHER_FREQUENCY_HZ: f32 = 2.0;

/// Container holding cached 3D node handles for the Ego vehicle hierarchy.
pub struct EgoHandles {
    /// Front-left tire node.
    pub tire_fl: Option<Node>,
    /// Front-right tire node.
    pub tire_fr: Option<Node>,
    /// Rear-left tire node.
    pub tire_rl: Option<Node>,
    /// Rear-right tire node.
    pub tire_rr: Option<Node>,
    /// Front-left door node.
    pub door_fl: Option<Node>,
    /// Front-right door node.
    pub door_fr: Option<Node>,
    /// Rear-left door node.
    pub door_rl: Option<Node>,
    /// Rear-right door node.
    pub door_rr: Option<Node>,
    /// Rear trunk door node.
    pub trunk_rear: Option<Node>,
    /// Left turn indicator light node.
    pub indicator_l: Option<Node>,
    /// Right turn indicator light node.
    pub indicator_r: Option<Node>,
    /// Brake lamp light node.
    pub brake_lamp: Option<Node>,
    /// Left turn indicator material handle.
    pub indicator_l_mat: Option<Material>,
    /// Right turn indicator material handle.
    pub indicator_r_mat: Option<Material>,
    /// Brake lamp material handle.
    pub brake_lamp_mat: Option<Material>,
    /// Front bumper center ultrasonic sensor node.
    pub ultrasonic_front_center: Option<Node>,
    /// Rear bumper center ultrasonic sensor node.
    pub ultrasonic_rear_center: Option<Node>,
    /// Front bumper ultrasonic sensor transform matrices.
    pub ultrasonic_front_sensors: Vec<glam::Mat4>,
    /// Rear bumper ultrasonic sensor transform matrices.
    pub ultrasonic_rear_sensors: Vec<glam::Mat4>,
}

fn find_node_recursive(node: &Node, name: &str) -> Option<Node> {
    if let Some(scene) = node.get_gltf_scene() {
        if let Some(found) = scene.get_or_create_node(name) {
            return Some(found);
        }
        let upper = name.to_uppercase();
        if let Some(found) = scene.get_or_create_node(&upper) {
            return Some(found);
        }
    }
    if let Some(found) = node.find_by_name(name) {
        return Some(found);
    }
    let upper = name.to_uppercase();
    if let Some(found) = node.find_by_name(&upper) {
        return Some(found);
    }
    for child in node.get_children() {
        if let Some(found) = find_node_recursive(&child, name) {
            return Some(found);
        }
    }
    None
}

impl EgoHandles {
    /// Resolves and caches node handles from the Ego vehicle root scene node.
    pub fn from_root(root: &Node) -> Self {
        let tire_fl = find_node_recursive(root, "tire_fl");
        let tire_fr = find_node_recursive(root, "tire_fr");
        let tire_rl = find_node_recursive(root, "tire_rl");
        let tire_rr = find_node_recursive(root, "tire_rr");

        let door_fl = find_node_recursive(root, "door_fl");
        let door_fr = find_node_recursive(root, "door_fr");
        let door_rl = find_node_recursive(root, "door_rl");
        let door_rr = find_node_recursive(root, "door_rr");
        let trunk_rear = find_node_recursive(root, "trunk_rear");

        let indicator_l = find_node_recursive(root, "indicator_l");
        let indicator_r = find_node_recursive(root, "indicator_r");
        let brake_lamp = find_node_recursive(root, "brake_lamp");

        let ultrasonic_front_center = find_node_recursive(root, "ultrasonic_front_center");
        let ultrasonic_rear_center = find_node_recursive(root, "ultrasonic_rear_center");
        let ultrasonic_front_start = find_node_recursive(root, "ultrasonic_front_start");
        let ultrasonic_front_end = find_node_recursive(root, "ultrasonic_front_end");
        let ultrasonic_rear_start = find_node_recursive(root, "ultrasonic_rear_start");
        let ultrasonic_rear_end = find_node_recursive(root, "ultrasonic_rear_end");

        let mut ultrasonic_front_sensors = Vec::new();
        let mut ultrasonic_rear_sensors = Vec::new();

        if let Some(ref start) = ultrasonic_front_start {
            ultrasonic_front_sensors.push(start.get_local_transform());
        }
        for i in 1..10 {
            if let Some(sensor) = find_node_recursive(root, &format!("ultrasonic_front_s{}", i)) {
                ultrasonic_front_sensors.push(sensor.get_local_transform());
            }
        }
        if let Some(ref end) = ultrasonic_front_end {
            ultrasonic_front_sensors.push(end.get_local_transform());
        }

        if let Some(ref start) = ultrasonic_rear_start {
            ultrasonic_rear_sensors.push(start.get_local_transform());
        }
        for i in 1..=6 {
            if let Some(sensor) = find_node_recursive(root, &format!("ultrasonic_rear_s{}", i)) {
                ultrasonic_rear_sensors.push(sensor.get_local_transform());
            }
        }
        if let Some(ref end) = ultrasonic_rear_end {
            ultrasonic_rear_sensors.push(end.get_local_transform());
        }

        for (idx, mat) in ultrasonic_front_sensors.iter().enumerate() {
            let (_, _, pos) = mat.to_scale_rotation_translation();
            log::trace!(
                "[EgoHandles] Front sensor [{}]: pos=({:.3}, {:.3}, {:.3})",
                idx,
                pos.x,
                pos.y,
                pos.z
            );
        }
        for (idx, mat) in ultrasonic_rear_sensors.iter().enumerate() {
            let (_, _, pos) = mat.to_scale_rotation_translation();
            log::trace!(
                "[EgoHandles] Rear sensor [{}]: pos=({:.3}, {:.3}, {:.3})",
                idx,
                pos.x,
                pos.y,
                pos.z
            );
        }

        let indicator_l_mat = indicator_l.as_ref().and_then(|node| {
            node.get_gltf_renderer()
                .and_then(|r| r.get_materials_by_name().get("indicator_l").cloned())
        });
        let indicator_r_mat = indicator_r.as_ref().and_then(|node| {
            node.get_gltf_renderer()
                .and_then(|r| r.get_materials_by_name().get("indicator_r").cloned())
        });
        let brake_lamp_mat = brake_lamp.as_ref().and_then(|node| {
            node.get_gltf_renderer()
                .and_then(|r| r.get_materials_by_name().get("brake_lamp").cloned())
        });

        Self {
            tire_fl,
            tire_fr,
            tire_rl,
            tire_rr,
            door_fl,
            door_fr,
            door_rl,
            door_rr,
            trunk_rear,
            indicator_l,
            indicator_r,
            brake_lamp,
            indicator_l_mat,
            indicator_r_mat,
            brake_lamp_mat,
            ultrasonic_front_center,
            ultrasonic_rear_center,
            ultrasonic_front_sensors,
            ultrasonic_rear_sensors,
        }
    }
}

use std::sync::{Arc, Mutex};

/// Feature module managing Ego vehicle state, node handles, and animations.
pub struct EgoVehicleAnimator {
    /// Cached Ego vehicle node handles.
    pub handles: Arc<Mutex<Option<EgoHandles>>>,
    /// Active Ego vehicle customizations (door factors, light states, steering angle).
    pub customizations: EgoCustomizations,
    /// Vehicle forward speed in m/s.
    pub speed: f32,
    /// Steering turn angle in degrees.
    pub turn_angle: f32,
    /// Rolling wheel rotation angle accumulator in degrees.
    pub wheel_rotation_deg: f32,
    /// Turn signal flasher phase accumulator (0.0 to 1.0).
    pub flasher_phase: f32,
    /// Active turn signal flasher blink state.
    pub flasher_on: bool,
}

impl Default for EgoVehicleAnimator {
    fn default() -> Self {
        Self::new()
    }
}

impl EgoVehicleAnimator {
    /// Creates a default `EgoVehicleAnimator`.
    pub fn new() -> Self {
        Self {
            handles: Arc::new(Mutex::new(None)),
            customizations: EgoCustomizations::default(),
            speed: 0.0,
            turn_angle: 0.0,
            wheel_rotation_deg: 0.0,
            flasher_phase: 0.0,
            flasher_on: false,
        }
    }

    /// Advances flasher phase accumulator and rolling wheel rotation angle.
    pub fn update(&mut self, dt_dur: Duration) {
        let dt = dt_dur.as_secs_f32();
        self.flasher_phase = (self.flasher_phase + dt * FLASHER_FREQUENCY_HZ).rem_euclid(1.0);
        self.flasher_on = self.flasher_phase < 0.5;

        let distance_rolled = self.speed * dt;
        let angle_delta_deg = (distance_rolled / DEFAULT_EGO_WHEEL_RADIUS_METERS).to_degrees();
        self.wheel_rotation_deg = (self.wheel_rotation_deg + angle_delta_deg).rem_euclid(360.0);

        if let Ok(guard) = self.handles.lock() {
            if let Some(ref handles) = *guard {
                apply_to_impress_ego_handles(
                    handles,
                    &self.customizations,
                    self.wheel_rotation_deg,
                    self.flasher_on,
                );
            }
        }
    }
}

/// Applies `EgoCustomizations` using cached `EgoHandles` in O(1) time.
pub fn apply_to_impress_ego_handles(
    handles: &EgoHandles,
    customizations: &EgoCustomizations,
    wheel_rotation_deg: f32,
    flasher_on: bool,
) {
    let steer_rad = customizations.get_wheel_steering_angle().to_radians();
    let spin_rad = wheel_rotation_deg.to_radians();

    if let Some(ref node) = handles.tire_fl {
        node.set_local_rotation(quat_from_euler(steer_rad, spin_rad, 0.0));
    }
    if let Some(ref node) = handles.tire_fr {
        node.set_local_rotation(quat_from_euler(steer_rad, spin_rad, 0.0));
    }
    if let Some(ref node) = handles.tire_rl {
        node.set_local_rotation(quat_from_euler(0.0, spin_rad, 0.0));
    }
    if let Some(ref node) = handles.tire_rr {
        node.set_local_rotation(quat_from_euler(0.0, spin_rad, 0.0));
    }

    let door_opening = customizations.get_door_opening();
    if let Some(ref node) = handles.door_fl {
        let yaw = (door_opening[0] * MAX_DOOR_OPEN_ANGLE_DEG).to_radians();
        node.set_local_rotation(quat_from_euler(yaw, 0.0, 0.0));
    }
    if let Some(ref node) = handles.door_fr {
        let yaw = (door_opening[1] * MAX_DOOR_OPEN_ANGLE_DEG).to_radians();
        node.set_local_rotation(quat_from_euler(yaw, 0.0, 0.0));
    }
    if let Some(ref node) = handles.door_rl {
        let yaw = (door_opening[2] * MAX_DOOR_OPEN_ANGLE_DEG).to_radians();
        node.set_local_rotation(quat_from_euler(yaw, 0.0, 0.0));
    }
    if let Some(ref node) = handles.door_rr {
        let yaw = (door_opening[3] * MAX_DOOR_OPEN_ANGLE_DEG).to_radians();
        node.set_local_rotation(quat_from_euler(yaw, 0.0, 0.0));
    }

    if let Some(ref node) = handles.trunk_rear {
        let pitch = (door_opening[5] * MAX_DOOR_OPEN_ANGLE_DEG).to_radians();
        node.set_local_rotation(quat_from_euler(0.0, pitch, 0.0));
    }

    let light_state = customizations.get_light_state();
    let is_left = light_state.turn_left.on();
    let is_right = light_state.turn_right.on();
    let is_brake = light_state.brakes.on();

    if let Some(ref mat) = handles.indicator_l_mat {
        let color = if is_left && flasher_on {
            Float4 { x: 1.0, y: 0.5, z: 0.0, w: 1.0 }
        } else {
            Float4 { x: 0.2, y: 0.1, z: 0.0, w: 1.0 }
        };
        mat.set_parameter_float4("baseColorFactor", color);
    }
    if let Some(ref mat) = handles.indicator_r_mat {
        let color = if is_right && flasher_on {
            Float4 { x: 1.0, y: 0.5, z: 0.0, w: 1.0 }
        } else {
            Float4 { x: 0.2, y: 0.1, z: 0.0, w: 1.0 }
        };
        mat.set_parameter_float4("baseColorFactor", color);
    }

    if let Some(ref mat) = handles.brake_lamp_mat {
        let color = if is_brake {
            Float4 { x: 1.0, y: 0.0, z: 0.0, w: 1.0 }
        } else {
            Float4 { x: 0.2, y: 0.0, z: 0.0, w: 1.0 }
        };
        mat.set_parameter_float4("baseColorFactor", color);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ego_vehicle_animator_stepping() {
        let mut ego = EgoVehicleAnimator::new();
        ego.speed = 10.0;
        ego.update(Duration::from_millis(16));
        assert!(ego.wheel_rotation_deg > 0.0);
    }
}
