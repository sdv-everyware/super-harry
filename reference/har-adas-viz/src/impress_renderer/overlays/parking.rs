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

//! Feature overlay module for front and rear parking sensor proximity visualizers.
//!
//! # Architectural & Mathematical Overview
//!
//! 1. **Hermite Spline Force Field Deformation**:
//!    Sensor telemetry distances (d1 .. d6) deform an unintruded bumper bounding arc (r_circle).
//!    The intrusion amount (delta_d = d_max - d_clamped) is interpolated across sensor nodes
//!    using Fritsch-Carlson monotone Hermite cubic splines (`compute_tangents`,
//!    `hermite_interp`), ensuring smooth, shape-preserving curves without overshooting or
//!    oscillation artifacts.
//!
//! 2. **Two-State `interp_and_snap` Dynamics**:
//!    When adjacent sensor intrusion differences exceed a physical threshold (intrusion
//!    difference > 0.5m), the continuous arc splits ("snaps") into disconnected segment arcs.
//!    A two-state interpolation parameter (`snap_states`) smoothly transitions between
//!    continuous Hermite curve shape (0.0) and step-function segment shape (1.0).
//!
//! 3. **0-Malloc Geometry Staging**:
//!    Memory allocation churn during 60 FPS rendering is eliminated using pre-allocated
//!    [`ArcStagingBuffers`] that reuse heap capacity frame-to-frame.
//!
//! 4. **Multi-Layer Ribbon Rendering**:
//!    - **Layer 2 (Symmetric Radial Outer Glow)**: Soft neon halo expanding outward along
//!      center-relative radial vectors (`(p - center).normalize()`).
//!    - **Layer 3 (3D Line Ribbon)**: Crisp 3D line ribbon with dynamic distance-based
//!      width (0.03m .. 0.12m) and color threshold gradients (Red/Amber/Grey).

use crate::impress_renderer::ego_animator::EgoHandles;
use crate::impress_renderer::spline_mesh::{up_tangent_quat, DynamicSplineMesh, SplineVertex};
use crate::impress_renderer::traffic_pool::TrafficEntityPool;
use impress::{Node, View};
use std::time::Duration;
use viz_framework::AssetMetadata;

/// Y elevation height (in meters) for parking sensor proximity arcs.
pub const PARKING_Y_ELEVATION: f32 = 0.0016;
/// Maximum distance threshold (1.0m) for unintruded bumper bubble arcs.
const BUBBLE_MAX_DIST: f32 = 1.0;
/// Proximity threshold (<= 0.5m) triggering Red warning zone.
const RED_DISTANCE: f32 = 0.5;
/// Proximity threshold (0.5m .. 0.8m) triggering Amber caution zone.
const AMBER_DISTANCE: f32 = 0.8;
/// Distance threshold (> 1.5m) triggering Grey inactive zone.
const GREY_DISTANCE: f32 = 1.5;

/// Computes the RGBA color gradient for a given sensor distance and opacity.
///
/// Smoothly interpolates across safety zones:
/// - **Red** (<= 0.5m): Immediate proximity danger.
/// - **Amber** (0.5m .. 0.8m): Intermediate obstacle caution.
/// - **Grey** (> 1.5m): Clear/inactive distance arc.
fn spline_color(distance: f32, opacity: f32) -> [f32; 4] {
    let lerp = |a: [f32; 4], b: [f32; 4], c: f32| -> [f32; 4] {
        let c = c.clamp(0.0, 1.0);
        let d = 1.0 - c;
        [a[0] * c + b[0] * d, a[1] * c + b[1] * d, a[2] * c + b[2] * d, a[3] * c + b[3] * d]
    };
    let red = [1.0, 0.0, 0.0, opacity];
    let amber = [1.0, 1.0, 0.0, opacity];
    let grey = [0.7, 0.7, 0.7, opacity];
    if distance > GREY_DISTANCE {
        return grey;
    }
    if distance > AMBER_DISTANCE {
        return lerp(
            amber,
            grey,
            1.0 - (distance - AMBER_DISTANCE) / (GREY_DISTANCE - AMBER_DISTANCE),
        );
    }
    if distance > RED_DISTANCE {
        return lerp(red, amber, 1.0 - (distance - RED_DISTANCE) / (AMBER_DISTANCE - RED_DISTANCE));
    }
    red
}

/// Evaluates Fritsch-Carlson monotone Hermite cubic spline tangents for node values
/// assuming unit x-spacing.
///
/// Prevents overshooting, spurious oscillations, and non-monotonic bumps along interpolated curves.
fn compute_tangents(values: &[f32], out_m: &mut Vec<f32>) {
    let n = values.len();
    out_m.resize(n, 0.0);
    if n < 2 {
        return;
    }
    if n == 2 {
        let slope = values[1] - values[0];
        out_m[0] = slope;
        out_m[1] = slope;
        return;
    }

    // Step 1: Compute secant slopes between adjacent node points (dx = 1.0).
    let mut delta = [0.0; 16];
    for i in 0..n - 1 {
        delta[i] = values[i + 1] - values[i];
    }

    out_m[0] = delta[0];
    out_m[n - 1] = delta[n - 2];

    // Step 2: Enforce monotonicity bounds on interior node slopes.
    for i in 1..n - 1 {
        if delta[i - 1] * delta[i] <= 0.0 {
            out_m[i] = 0.0;
        } else {
            let w1 = 2.0 * delta[i].abs() + delta[i - 1].abs();
            let w2 = delta[i].abs() + 2.0 * delta[i - 1].abs();
            let slope = (w1 * delta[i - 1] + w2 * delta[i]) / (w1 + w2);

            let max_slope = 3.0 * delta[i - 1].abs().min(delta[i].abs());
            if slope.abs() > max_slope {
                out_m[i] = max_slope * slope.signum();
            } else {
                out_m[i] = slope;
            }
        }
    }
}

/// Evaluates standard cubic Hermite polynomial basis functions for curve parameter `x`.
fn hermite_interp(x: f32, x0: f32, x1: f32, y0: f32, y1: f32, m0: f32, m1: f32) -> f32 {
    let h = x1 - x0;
    if h < 1e-6 {
        return y0;
    }
    let t = (x - x0) / h;
    let t2 = t * t;
    let t3 = t2 * t;

    // Cubic Hermite basis functions
    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;

    h00 * y0 + h10 * h * m0 + h01 * y1 + h11 * h * m1
}

/// Solves quadratic ray-circle intersection `a*t^2 + b*t + c = 0` for ray parameter `t`.
///
/// Used to project sensor directional rays onto the unintruded bumper bounding circle `r_circle`.
fn ray_circle_intersect(
    origin: glam::Vec2,
    direction: glam::Vec2,
    center: glam::Vec2,
    radius: f32,
) -> Option<f32> {
    let v = origin - center;
    let a = direction.dot(direction);
    let b = 2.0 * v.dot(direction);
    let c = v.dot(v) - radius * radius;

    let discriminant = b * b - 4.0 * a * c;
    if discriminant >= 0.0 {
        let sqrt_d = discriminant.sqrt();
        let inv_2a = 1.0 / (2.0 * a);
        let t1 = (-b + sqrt_d) * inv_2a;
        let t2 = (-b - sqrt_d) * inv_2a;

        let mut min_t = None;
        if t1 > -1e-4 {
            min_t = Some(t1);
        }
        if t2 > -1e-4 {
            min_t = match min_t {
                Some(curr) => Some(curr.min(t2)),
                None => Some(t2),
            };
        }
        min_t
    } else {
        None
    }
}

/// Individual curve sample point along the parking sensor arc.
pub struct CurvePoint {
    /// 2D position in vehicle space.
    pub p: glam::Vec2,
    /// Distance reading from telemetry.
    pub dist: f32,
    /// Maximum unintruded bounding distance limit.
    pub d_max: f32,
    /// Opacity value computed for this sample.
    pub opacity: f32,
}

/// Pre-allocated staging buffer storage that eliminates heap allocations during real-time
/// rendering.
#[derive(Default)]
pub struct ArcStagingBuffers {
    /// Sensor origin positions in 2D vehicle space.
    pub origins: Vec<glam::Vec2>,
    /// Sensor forward direction vectors.
    pub dirs: Vec<glam::Vec2>,
    /// Raw telemetry distance readings (d1 .. dn).
    pub raw_ds: Vec<f32>,
    /// Unintruded ray distance limits (d_max).
    pub dmaxs: Vec<f32>,
    /// Sensor intrusion deformation values (delta_d).
    pub sensor_def_amounts: Vec<f32>,
    /// Tangent slope values for Hermite cubic spline interpolation.
    pub tangents_def: Vec<f32>,
    /// Sampled curve points along the sensor arc.
    pub curve_points: Vec<CurvePoint>,
    /// Staged GPU vertex buffer primitives.
    pub vertices: Vec<SplineVertex>,
    /// Staged GPU index buffer primitives.
    pub indices: Vec<u32>,
}

impl ArcStagingBuffers {
    /// Clears staging lengths while retaining pre-allocated heap capacity across frames.
    pub fn clear(&mut self) {
        self.origins.clear();
        self.dirs.clear();
        self.raw_ds.clear();
        self.dmaxs.clear();
        self.sensor_def_amounts.clear();
        self.tangents_def.clear();
        self.curve_points.clear();
        self.vertices.clear();
        self.indices.clear();
    }
}

/// Feature overlay struct managing front and rear parking sensor proximity visualizers.
pub struct ParkingSensorOverlay {
    /// Dynamic GPU spline mesh for front bumper proximity arc.
    pub front_mesh: Option<DynamicSplineMesh>,
    /// Dynamic GPU spline mesh for rear bumper proximity arc.
    pub rear_mesh: Option<DynamicSplineMesh>,
    /// Master toggle for active parking visualizer rendering.
    pub show_sensors: bool,
    /// Telemetry distance array (d1 .. d6) for front sensors.
    pub front_sensors: Vec<f32>,
    /// Telemetry distance array (d1 .. d6) for rear sensors.
    pub rear_sensors: Vec<f32>,
    /// Two-state interpolation snap parameters for front sensor segments.
    pub front_snap_states: Vec<f32>,
    /// Two-state interpolation snap parameters for rear sensor segments.
    pub rear_snap_states: Vec<f32>,
    /// Zero-malloc staging buffer for front bumper geometry generation.
    pub front_staging: ArcStagingBuffers,
    /// Zero-malloc staging buffer for rear bumper geometry generation.
    pub rear_staging: ArcStagingBuffers,
}

impl Default for ParkingSensorOverlay {
    fn default() -> Self {
        Self::new(None, None)
    }
}

impl ParkingSensorOverlay {
    /// Allocates front and rear parking sensor arc mesh resources (Y = 0.0016).
    pub fn new(view_opt: Option<&View>, scene_root_opt: Option<&Node>) -> Self {
        let (front_mesh, rear_mesh) = if let (Some(v), Some(r)) = (view_opt, scene_root_opt) {
            let front = DynamicSplineMesh::new(v, 512, 1024, PARKING_Y_ELEVATION).map(|sm| {
                sm.node.set_parent(r);
                sm.node.set_enabled(false);
                sm
            });
            let rear = DynamicSplineMesh::new(v, 512, 1024, PARKING_Y_ELEVATION).map(|sm| {
                sm.node.set_parent(r);
                sm.node.set_enabled(false);
                sm
            });
            (front, rear)
        } else {
            (None, None)
        };

        Self {
            front_mesh,
            rear_mesh,
            show_sensors: false,
            front_sensors: Vec::new(),
            rear_sensors: Vec::new(),
            front_snap_states: Vec::new(),
            rear_snap_states: Vec::new(),
            front_staging: ArcStagingBuffers::default(),
            rear_staging: ArcStagingBuffers::default(),
        }
    }

    /// Configures parent scene node for parking sensor meshes.
    pub fn set_parent(&self, parent: &Node) {
        if let Some(ref mesh) = self.front_mesh {
            mesh.node.set_parent(parent);
        }
        if let Some(ref mesh) = self.rear_mesh {
            mesh.node.set_parent(parent);
        }
    }

    /// Disables visibility of parking sensor proximity arcs.
    pub fn hide(&self) {
        if let Some(ref mesh) = self.front_mesh {
            mesh.node.set_enabled(false);
        }
        if let Some(ref mesh) = self.rear_mesh {
            mesh.node.set_enabled(false);
        }
    }

    /// Renders front and rear parking sensor proximity arcs matching legacy distance threshold
    /// colors.
    pub fn render(
        &mut self,
        view_opt: Option<&View>,
        ego_handles_opt: Option<&EgoHandles>,
        dt_dur: Duration,
        metadata_opt: Option<&AssetMetadata>,
    ) {
        if !self.show_sensors {
            self.hide();
            return;
        }

        let (Some(view), Some(handles)) = (view_opt, ego_handles_opt) else {
            return;
        };

        let ego_scale = TrafficEntityPool::calculate_model_scale("EGO", metadata_opt);
        let dt = dt_dur.as_secs_f32();

        let front_center_z = handles
            .ultrasonic_front_center
            .as_ref()
            .map(|n| n.get_local_position().z)
            .unwrap_or(2.318);
        let rear_center_z = handles
            .ultrasonic_rear_center
            .as_ref()
            .map(|n| n.get_local_position().z)
            .unwrap_or(-1.822);
        let front_center = glam::Vec2::new(0.0, front_center_z * ego_scale);
        let rear_center = glam::Vec2::new(0.0, rear_center_z * ego_scale);

        if self.front_snap_states.len() < handles.ultrasonic_front_sensors.len().saturating_sub(1) {
            self.front_snap_states
                .resize(handles.ultrasonic_front_sensors.len().saturating_sub(1), 0.0);
        }
        if self.rear_snap_states.len() < handles.ultrasonic_rear_sensors.len().saturating_sub(1) {
            self.rear_snap_states
                .resize(handles.ultrasonic_rear_sensors.len().saturating_sub(1), 0.0);
        }

        build_sensor_arc_mesh(
            &handles.ultrasonic_front_sensors,
            &self.front_sensors,
            front_center,
            &mut self.front_snap_states,
            ego_scale,
            dt,
            &mut self.front_staging,
        );

        if let Some(ref mut mesh) = self.front_mesh {
            if !self.front_staging.vertices.is_empty() {
                mesh.update(view, &self.front_staging.vertices, &self.front_staging.indices);
                mesh.node.set_enabled(true);
            } else {
                mesh.node.set_enabled(false);
            }
        }

        build_sensor_arc_mesh(
            &handles.ultrasonic_rear_sensors,
            &self.rear_sensors,
            rear_center,
            &mut self.rear_snap_states,
            ego_scale,
            dt,
            &mut self.rear_staging,
        );
        if let Some(ref mut mesh) = self.rear_mesh {
            if !self.rear_staging.vertices.is_empty() {
                mesh.update(view, &self.rear_staging.vertices, &self.rear_staging.indices);
                mesh.node.set_enabled(true);
            } else {
                mesh.node.set_enabled(false);
            }
        }
    }
}

/// Evaluates Hermite spline force field deformation and populates 0-malloc staging geometry
/// for a single sensor arc.
fn build_sensor_arc_mesh(
    sensors: &[glam::Mat4],
    distances: &[f32],
    center: glam::Vec2,
    snap_states: &mut [f32],
    ego_scale: f32,
    dt: f32,
    staging: &mut ArcStagingBuffers,
) {
    staging.clear();
    if sensors.len() < 2 || distances.is_empty() {
        return;
    }

    let snap_threshold = 0.5;
    let snap_join_speed = 20.0;
    let snap_break_speed = 5.0;
    let _snap_opacity_power = 0.25;

    // Step 1: Transform sensor node positions/rotations and store raw telemetry distances.
    for i in 0..sensors.len() {
        let dist = distances.get(i).copied().unwrap_or(BUBBLE_MAX_DIST);

        let transform = sensors[i];
        let (_, rot, pos) = transform.to_scale_rotation_translation();
        let origin = glam::Vec2::new(pos.x * ego_scale, pos.z * ego_scale);

        let dir_3d = rot * glam::Vec3::new(0.0, 1.0, 0.0);
        let mut direction = glam::Vec2::new(dir_3d.x, dir_3d.z);
        if direction.length() > 0.0001 {
            direction = direction.normalize();
        } else {
            direction = glam::Vec2::new(0.0, 1.0);
        }

        staging.origins.push(origin);
        staging.dirs.push(direction);
        staging.raw_ds.push(dist);
    }

    // Step 2: Compute maximum unintruded bumper bounding circle radius (r_circle).
    let mut r_circle = 0.0_f32;
    for i in 0..sensors.len() {
        let p_limit = staging.origins[i] + staging.dirs[i] * BUBBLE_MAX_DIST;
        let r = (p_limit - center).length();
        if r > r_circle {
            r_circle = r;
        }
    }

    let num_sensors = sensors.len();
    let steps_per_segment = 40;
    let total_steps = (num_sensors - 1) * steps_per_segment;

    // Step 3: Compute sensor intrusion deformation amounts (delta_d = d_max - d_clamped).
    staging.sensor_def_amounts.resize(num_sensors, 0.0);
    for i in 0..num_sensors {
        let d_val = staging.raw_ds[i];
        if let Some(t_circle) =
            ray_circle_intersect(staging.origins[i], staging.dirs[i], center, r_circle)
        {
            let d_max = t_circle;
            let clamped_d = d_val.min(d_max);
            staging.sensor_def_amounts[i] = d_max - clamped_d;
        } else {
            staging.sensor_def_amounts[i] = 0.0;
        }
    }

    staging.dmaxs.resize(num_sensors, BUBBLE_MAX_DIST);
    for i in 0..num_sensors {
        if let Some(t_circle) =
            ray_circle_intersect(staging.origins[i], staging.dirs[i], center, r_circle)
        {
            staging.dmaxs[i] = t_circle;
        }
    }

    // Step 4: Step two-state `snap_states` parameters (0.0 .. 1.0) for join/break dynamics.
    for i in 0..num_sensors.saturating_sub(1) {
        let dist_i = staging.raw_ds[i];
        let dist_next = staging.raw_ds[i + 1];
        let dmax_i = staging.dmaxs[i];
        let dmax_next = staging.dmaxs[i + 1];

        let intrusion_i = (dmax_i - dist_i).max(0.0);
        let intrusion_next = (dmax_next - dist_next).max(0.0);

        let target = if (intrusion_i - intrusion_next).abs() > snap_threshold { 1.0 } else { 0.0 };
        let speed = if target == 0.0 { snap_join_speed } else { snap_break_speed };
        snap_states[i] += (target - snap_states[i]) * (dt * speed).min(1.0);
    }

    compute_tangents(&staging.sensor_def_amounts, &mut staging.tangents_def);

    // Step 5: Evaluate Hermite spline force field deformation and sample 40 sub-step points
    // per segment.
    for idx in 0..=total_steps {
        let s_index = idx as f32 / steps_per_segment as f32;
        let seg_idx = (idx / steps_per_segment).min(num_sensors - 2);

        let s0 = seg_idx as f32;
        let s1 = (seg_idx + 1) as f32;
        let y0 = staging.sensor_def_amounts[seg_idx];
        let y1 = staging.sensor_def_amounts[seg_idx + 1];
        let m0 = staging.tangents_def[seg_idx];
        let m1 = staging.tangents_def[seg_idx + 1];

        let snap = snap_states[seg_idx];
        let i_base = seg_idx;
        let t_sub = s_index - s0;

        let val_n = hermite_interp(s_index, s0, s1, y0, y1, m0, m1);
        let val_s = if t_sub < 0.5 { y0 } else { y1 };
        let interp_def = val_n + (val_s - val_n) * snap;

        let orig = staging.origins[i_base].lerp(staging.origins[i_base + 1], t_sub);
        let dir = staging.dirs[i_base].lerp(staging.dirs[i_base + 1], t_sub).normalize();

        if let Some(t_circle) = ray_circle_intersect(orig, dir, center, r_circle) {
            let d_max = t_circle;
            let final_d = (d_max - interp_def).max(0.0);
            let p_final = orig + dir * final_d;

            let end_fade_range = 0.5_f32;
            let mut opacity_multiplier = 1.0_f32;
            if s_index < end_fade_range {
                let f = s_index / end_fade_range;
                opacity_multiplier *= f.powf(1.5);
            } else if s_index > (num_sensors as f32 - 1.0 - end_fade_range) {
                let f = (num_sensors as f32 - 1.0 - s_index) / end_fade_range;
                opacity_multiplier *= f.powf(1.5);
            }

            let opacity = 0.6 * opacity_multiplier;
            let val_n_dist =
                staging.raw_ds[i_base] * (1.0 - t_sub) + staging.raw_ds[i_base + 1] * t_sub;
            let val_s_dist =
                if t_sub < 0.5 { staging.raw_ds[i_base] } else { staging.raw_ds[i_base + 1] };
            let dist = val_n_dist + (val_s_dist - val_n_dist) * snap;

            staging.curve_points.push(CurvePoint { p: p_final, dist, d_max, opacity });
        }
    }

    if staging.curve_points.len() < 2 {
        return;
    }

    let tangents_quat = up_tangent_quat();
    let make_vertex = |p: glam::Vec2, y: f32, color: [f32; 4]| -> SplineVertex {
        SplineVertex {
            position: [p.x, y, p.y],
            tangents: tangents_quat,
            color,
            uv0: [0.0, 0.0],
            uv1: [0.0, 0.0],
        }
    };

    fn line_width(distance: f32, d_max: f32) -> f32 {
        let min_width = 0.03;
        let max_width = 0.12;
        if distance >= d_max {
            min_width
        } else {
            let factor = (d_max - distance) / (d_max - RED_DISTANCE).max(0.001);
            let factor = factor.clamp(0.0, 1.0);
            min_width + (max_width - min_width) * factor
        }
    }

    // Step 6: Generate Layer 2 (Symmetric Radial Outer Glow Ribbon Quads)
    for (idx, pd) in staging.curve_points.iter().enumerate() {
        let radial_dir = (pd.p - center).normalize();
        let glow_width = line_width(pd.dist, pd.d_max) * 2.5;

        let p_inner = pd.p;
        let p_outer = pd.p + radial_dir * glow_width;

        let color_inner = spline_color(pd.dist, pd.opacity * 0.4);
        let color_outer = [color_inner[0], color_inner[1], color_inner[2], 0.0];

        let v_inner = make_vertex(p_inner, 0.0005, color_inner);
        let v_outer = make_vertex(p_outer, 0.0005, color_outer);

        let v_idx = staging.vertices.len() as u32;
        staging.vertices.push(v_inner);
        staging.vertices.push(v_outer);

        if idx > 0 {
            let snap = if (idx - 1) / steps_per_segment < snap_states.len() {
                snap_states[(idx - 1) / steps_per_segment]
            } else {
                0.0
            };
            let t_rel = ((idx - 1) % steps_per_segment) as f32 / (steps_per_segment as f32);
            let crossing_break = snap > 0.01
                && t_rel < 0.5
                && ((idx % steps_per_segment) as f32 / (steps_per_segment as f32)) >= 0.5;

            if !crossing_break {
                staging.indices.extend_from_slice(&[
                    v_idx - 2,
                    v_idx - 1,
                    v_idx,
                    v_idx,
                    v_idx - 1,
                    v_idx + 1,
                ]);
            }
        }
    }

    // Step 7: Compute curve tangents with break clamping at split segment midpoints.
    for i in 0..staging.curve_points.len() {
        let t_val = (i as f32) / (steps_per_segment as f32);
        let seg_idx = (t_val.floor() as usize).min(snap_states.len().saturating_sub(1));
        let t_rel = t_val - (seg_idx as f32);
        let snap = if seg_idx < snap_states.len() { snap_states[seg_idx] } else { 0.0 };

        let mut prev = if i == 0 { 0 } else { i - 1 };
        let mut next = if i == staging.curve_points.len() - 1 { i } else { i + 1 };

        if snap > 0.01 {
            if (t_rel - 0.5).abs() < 1e-4 {
                prev = i;
            } else if (i + 1) % steps_per_segment == steps_per_segment / 2 {
                next = i;
            }
        }

        let mut tangent = staging.curve_points[next].p - staging.curve_points[prev].p;
        if tangent.length() > 1e-4 {
            tangent = tangent.normalize();
        } else if i > 0 {
            tangent = (staging.curve_points[i].p - staging.curve_points[i - 1].p).normalize();
        } else {
            tangent = glam::Vec2::new(0.0, 1.0);
        }
        staging.dirs.push(tangent);
    }

    // Step 8: Generate Layer 3 (3D Line Ribbon Quads) with dynamic width
    for (idx, pd) in staging.curve_points.iter().enumerate() {
        let tangent = staging.dirs[idx];
        let normal = glam::Vec2::new(-tangent.y, tangent.x);
        let half_w = line_width(pd.dist, pd.d_max) * 0.5;

        let p_left = pd.p - normal * half_w;
        let p_right = pd.p + normal * half_w;

        let color = spline_color(pd.dist, pd.opacity.powi(2));

        let v_left = make_vertex(p_left, 0.001, color);
        let v_right = make_vertex(p_right, 0.001, color);

        let v_idx = staging.spline_vertices.len() as u32;
        staging.spline_vertices.push(v_left);
        staging.spline_vertices.push(v_right);

        if idx > 0 {
            let snap = if (idx - 1) / steps_per_segment < snap_states.len() {
                snap_states[(idx - 1) / steps_per_segment]
            } else {
                0.0
            };
            let t_rel = ((idx - 1) % steps_per_segment) as f32 / (steps_per_segment as f32);
            let crossing_break = snap > 0.01
                && t_rel < 0.5
                && ((idx % steps_per_segment) as f32 / (steps_per_segment as f32)) >= 0.5;

            if !crossing_break {
                staging.spline_indices.extend_from_slice(&[
                    v_idx - 2,
                    v_idx - 1,
                    v_idx,
                    v_idx,
                    v_idx - 1,
                    v_idx + 1,
                ]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_parking_sensor_overlay_construction() {
        let mut parking = ParkingSensorOverlay::new(None, None);
        assert!(parking.front_mesh.is_none());
        assert!(parking.rear_mesh.is_none());
        parking.render(None, None, Duration::from_secs(0), None);
    }

    #[test]
    fn test_spline_color_gradient_thresholds() {
        // Grey (> 1.5m)
        let grey = spline_color(2.0, 1.0);
        assert_eq!(grey[0], 0.7);
        assert_eq!(grey[1], 0.7);
        assert_eq!(grey[2], 0.7);

        // Red (<= 0.5m)
        let red = spline_color(0.2, 1.0);
        assert_eq!(red[0], 1.0);
        assert_eq!(red[1], 0.0);
        assert_eq!(red[2], 0.0);

        // Amber range (between 0.5m and 0.8m)
        let amber = spline_color(0.65, 1.0);
        assert_eq!(amber[0], 1.0);
        assert!(amber[1] > 0.0 && amber[1] < 1.0);
    }

    #[test]
    fn test_ray_circle_intersect_math() {
        let origin = glam::Vec2::new(0.0, 0.0);
        let direction = glam::Vec2::new(0.0, 1.0);
        let center = glam::Vec2::new(0.0, 0.0);
        let radius = 5.0;

        let t = ray_circle_intersect(origin, direction, center, radius);
        assert!(t.is_some());
        assert!((t.unwrap() - 5.0).abs() < 1e-4);
    }

    #[test]
    fn test_hermite_interp_smoothness() {
        let val = hermite_interp(0.5, 0.0, 1.0, 0.0, 10.0, 0.0, 0.0);
        assert!((val - 5.0).abs() < 1e-3);
    }

    #[test]
    fn test_build_sensor_arc_mesh_generation() {
        let mut snap_states = vec![0.0; 3];
        let sensors = vec![
            glam::Mat4::from_translation(glam::Vec3::new(-1.0, 0.0, 2.0)),
            glam::Mat4::from_translation(glam::Vec3::new(-0.3, 0.0, 2.2)),
            glam::Mat4::from_translation(glam::Vec3::new(0.3, 0.0, 2.2)),
            glam::Mat4::from_translation(glam::Vec3::new(1.0, 0.0, 2.0)),
        ];
        let distances = vec![0.4, 0.6, 0.8];
        let center = glam::Vec2::new(0.0, 2.0);

        let mut staging = ArcStagingBuffers::default();
        build_sensor_arc_mesh(
            &sensors,
            &distances,
            center,
            &mut snap_states,
            1.0,
            0.016,
            &mut staging,
        );

        assert!(!staging.vertices.is_empty());
        assert!(!staging.indices.is_empty());
        assert_eq!(staging.indices.len() % 3, 0); // Must produce valid triangle primitives
    }
}
