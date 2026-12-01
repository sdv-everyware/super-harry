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

use adas_renderer::{model, RenderGeometry, RenderGeometryPrimitive, RenderModel, Renderer};

use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

use glam::{Mat4, Vec2, Vec4};

const BUBBLE_MAX_DIST: f32 = 1.0;

/// ParkingSpline visualizes the raw ultrasonic parking sensor data.
///
/// The visual goal is a continuous "force field" or "bubble" that surrounds the
/// front and rear of the vehicle. When objects are detected nearby, this bubble
/// smoothly deforms and pushes inward toward the sensor detecting the object,
/// visually wrapping around the intrusion. The line thickness, opacity, and color
/// also dynamically change to indicate proximity and danger.
///
/// Algorithm & Mathematical Approach:
/// 1.  **The Base Bubble**: We don't try to draw a curve through 2D points directly,
///     as sparse points cause "lumpiness". Instead, we calculate a mathematically
///     perfect bounding circle `r_circle` that represents the maximum reach
///     (`BUBBLE_MAX_DIST`) of the sensors.
/// 2.  **Parametric Deformation Field**: Each sensor measures a `clamped_dist`
///     along its pointing vector. The difference between the bubble edge `d_max`
///     and the sensor reading `d` becomes a deformation vector pushing inward.
/// 3.  **Stable Interpolation**: To prevent erratic flickering when sensor values
///     update, we strictly map these deformation values to a stable 1D index
///     (the fixed layout order of the sensors around the bumper). We use a
///     Fritsch-Carlson Monotone Cubic Hermite Spline to smoothly interpolate
///     the deformation amount across these indices. This guarantees no overshoots
///     (no lumpiness) and rock-solid frame-to-frame stability.
/// 4.  **Final Evaluation**: The final rendered curve is exactly:
///     `PerfectCircleArc(t) - InterpolatedDeformationVector(t)`. If a sensor
///     reads 0.0, the deformation explicitly pulls the curve all the way back
///     to the exact physical coordinate of the sensor on the car.
pub struct ParkingSpline {
    front_sensors: Vec<Mat4>,
    rear_sensors: Vec<Mat4>,
    current_front_sensor_values: Vec<f32>,
    current_rear_sensor_values: Vec<f32>,
    front_snap_states: Vec<f32>,
    rear_snap_states: Vec<f32>,
    pub(crate) geometry: RenderGeometry,
    shader: model::Shader,
    front_center: Vec2,
    rear_center: Vec2,
    pulse_time: f32,
}

impl PartialEq for ParkingSpline {
    fn eq(&self, other: &Self) -> bool {
        self.front_sensors == other.front_sensors
            && self.rear_sensors == other.rear_sensors
            && self.current_front_sensor_values == other.current_front_sensor_values
            && self.current_rear_sensor_values == other.current_rear_sensor_values
            && self.front_snap_states == other.front_snap_states
            && self.rear_snap_states == other.rear_snap_states
    }
}

fn find_sensors(car: &RenderModel, zone: &str, sensors: &mut Vec<Mat4>) {
    let synthetic_start = car.node_transform(format!("ultrasonic_{}_start", zone).as_str());
    let synthetic_end = car.node_transform(format!("ultrasonic_{}_end", zone).as_str());

    if let Some(start) = synthetic_start {
        sensors.push(start);
    }

    for i in 1..10 {
        let sensor_name = format!("ultrasonic_{}_s{}", zone, i);

        if let Some(transform) = car.node_transform(sensor_name.as_str()) {
            sensors.push(transform);
        }
    }

    if let Some(end) = synthetic_end {
        sensors.push(end);
    }

    // If we have sensors but no start/end, duplicate first/last to act as anchors
    if !sensors.is_empty() {
        if synthetic_start.is_none() {
            sensors.insert(0, sensors[0]);
        }
        if synthetic_end.is_none() {
            sensors.push(sensors[sensors.len() - 1]);
        }
    }
}

fn find_centers(car: &RenderModel) -> (Vec2, Vec2) {
    let bounds = car.bounding_box();
    let mut front_center = Vec2::new(0.0, bounds.max[2]);
    let start = car.node_transform("ultrasonic_front_center");
    if let Some(transform) = start {
        let point = Vec4::new(0.0, 0.0, 0.0, 1.0);
        let center_point = transform * point;
        front_center = Vec2::new(center_point.x, center_point.z);
    }

    let mut rear_center = Vec2::new(0.0, bounds.min[2]);
    let rear = car.node_transform("ultrasonic_rear_center");
    if let Some(transform) = rear {
        let point = Vec4::new(0.0, 0.0, 0.0, 1.0);
        let center_point = transform * point;
        rear_center = Vec2::new(center_point.x, center_point.z);
    }

    (front_center, rear_center)
}

const RED_DISTANCE: f32 = 0.5;
const AMBER_DISTANCE: f32 = 0.8;
const GREY_DISTANCE: f32 = 1.5;

// Return an appropriate color for the spline based on the sensor distance.
fn spline_color(distance: f32, opacity: f32) -> [f32; 4] {
    let lerp = |a: [f32; 4], b: [f32; 4], c: f32| -> [f32; 4] {
        let c = c.clamp(0.0, 1.0); // clamp between 0 and 1.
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

fn compute_tangents(x: &[f32], y: &[f32]) -> Vec<f32> {
    let n = x.len();
    let mut m = vec![0.0; n];
    if n < 2 {
        return m;
    }
    if n == 2 {
        let slope = (y[1] - y[0]) / (x[1] - x[0]);
        m[0] = slope;
        m[1] = slope;
        return m;
    }

    let mut delta = vec![0.0; n - 1];
    for i in 0..n - 1 {
        let dx = x[i + 1] - x[i];
        if dx > 1e-6 {
            delta[i] = (y[i + 1] - y[i]) / dx;
        } else {
            delta[i] = 0.0;
        }
    }

    m[0] = delta[0];
    m[n - 1] = delta[n - 2];

    for i in 1..n - 1 {
        if delta[i - 1] * delta[i] <= 0.0 {
            m[i] = 0.0;
        } else {
            let w1 = 2.0 * delta[i].abs() + delta[i - 1].abs();
            let w2 = delta[i].abs() + 2.0 * delta[i - 1].abs();
            let slope = (w1 * delta[i - 1] + w2 * delta[i]) / (w1 + w2);

            let max_slope = 3.0 * delta[i - 1].abs().min(delta[i].abs());
            if slope.abs() > max_slope {
                m[i] = max_slope * slope.signum();
            } else {
                m[i] = slope;
            }
        }
    }
    m
}

fn hermite_interp(x: f32, x0: f32, x1: f32, y0: f32, y1: f32, m0: f32, m1: f32) -> f32 {
    let h = x1 - x0;
    if h < 1e-6 {
        return y0;
    }
    let t = (x - x0) / h;
    let t2 = t * t;
    let t3 = t2 * t;

    let h00 = 2.0 * t3 - 3.0 * t2 + 1.0;
    let h10 = t3 - 2.0 * t2 + t;
    let h01 = -2.0 * t3 + 3.0 * t2;
    let h11 = t3 - t2;

    h00 * y0 + h10 * h * m0 + h01 * y1 + h11 * h * m1
}

impl ParkingSpline {
    /// Initializes a new `ParkingSpline` instance.
    ///
    /// Locates the required ultrasonic sensor nodes on the provided `RenderModel`
    /// and pre-compiles the shader and geometry buffers used for rendering.
    pub fn new(renderer: &mut Renderer, car: &RenderModel) -> ParkingSpline {
        let mut front_sensors = Vec::new();
        let mut rear_sensors = Vec::new();
        find_sensors(car, "front", &mut front_sensors);
        find_sensors(car, "rear", &mut rear_sensors);
        let (front_center, rear_center) = find_centers(car);

        // Create the shader and geometry object for the spline.
        let v_shader = include_str!("shaders/parking_spline.vert");
        let f_shader = include_str!("shaders/parking_spline.frag");
        let uniforms: Vec<model::Uniform> = vec![
            model::Uniform::ModelMatrix,
            model::Uniform::ViewProjectionMatrix,
            model::Uniform::UniformVec2("u_FrontPulseCenter".into(), [0.0, 0.0]),
            model::Uniform::UniformFloat("u_FrontPulseRadius".into(), 0.0),
            model::Uniform::UniformVec2("u_RearPulseCenter".into(), [0.0, 0.0]),
            model::Uniform::UniformFloat("u_RearPulseRadius".into(), 0.0),
            model::Uniform::UniformFloat("u_PulseBackDist".into(), 0.1),
            model::Uniform::UniformFloat("u_PulseFrontDist".into(), 0.2),
            model::Uniform::UniformFloat("u_PulsePeak".into(), 1.5),
            model::Uniform::UniformFloat("u_PulseDip".into(), 0.2),
        ];
        let mut s = DefaultHasher::new();
        v_shader.hash(&mut s);
        f_shader.hash(&mut s);

        let shader = model::Shader {
            vertex_source: std::borrow::Cow::Borrowed(v_shader),
            fragment_source: std::borrow::Cow::Borrowed(f_shader),
            hash: s.finish(),
            uniforms: std::borrow::Cow::Owned(uniforms),
            blend: true,
            double_sided: true,
        };
        let geometry = renderer.load_geometry(&[], &[], &[], &[]);
        let front_snap_states = vec![0.0; front_sensors.len().saturating_sub(1)];
        let rear_snap_states = vec![0.0; rear_sensors.len().saturating_sub(1)];

        ParkingSpline {
            front_sensors,
            rear_sensors,
            current_front_sensor_values: Vec::new(),
            current_rear_sensor_values: Vec::new(),
            front_snap_states,
            rear_snap_states,
            geometry,
            shader,
            front_center,
            rear_center,
            pulse_time: 0.0,
        }
    }

    /// Evaluates current sensor distances and updates the spline geometry.
    ///
    /// The algorithm maps the provided `front_distances` and `rear_distances`
    /// to the physical layout of the sensors, computing intersecting radial vectors
    /// to deform the base "bubble" shape. It applies Monotone Cubic Hermite Spline
    /// interpolation to smooth the geometry, generates vertices, and updates the
    /// internal `RenderGeometry` buffer stored on the GPU.
    pub fn evaluate(
        &mut self,
        renderer: &mut Renderer,
        front_distances: &[f32],
        rear_distances: &[f32],
        dt: f32,
    ) {
        self.pulse_time += dt;
        self.current_front_sensor_values = front_distances.to_vec();
        self.current_rear_sensor_values = rear_distances.to_vec();

        let pulse_back_dist = 0.4;
        let pulse_front_dist = 0.3;
        let pulse_peak = 2.9;
        let pulse_dip = 0.7;

        let snap_threshold = 0.5;
        let snap_join_speed = 20.0;
        let snap_break_speed = 5.0;
        let snap_opacity_power = 0.25;

        let mut geometry_vertices = Vec::new();
        let mut geometry_indices = Vec::new();

        fn ray_circle_intersect(
            origin: Vec2,
            direction: Vec2,
            center: Vec2,
            radius: f32,
        ) -> Option<f32> {
            let v = origin - center;
            let a = direction.dot(direction);
            let b = 2.0 * v.dot(direction);
            let c = v.dot(v) - radius * radius;

            let discriminant = b * b - 4.0 * a * c;
            if discriminant >= 0.0 {
                let t1 = (-b + discriminant.sqrt()) / (2.0 * a);
                let t2 = (-b - discriminant.sqrt()) / (2.0 * a);
                let mut valid_ts = vec![];
                if t1 > -1e-4 {
                    valid_ts.push(t1);
                }
                if t2 > -1e-4 {
                    valid_ts.push(t2);
                }
                if valid_ts.is_empty() {
                    return None;
                }
                valid_ts.sort_by(|a, b| a.total_cmp(b));
                Some(valid_ts[0])
            } else {
                None
            }
        }

        fn fill_opacity(distance: f32, d_max: f32) -> f32 {
            let t = (d_max - distance) / (d_max - RED_DISTANCE).max(0.001);
            let t = t.clamp(0.0, 1.0);
            0.6 * t
        }

        fn line_width(distance: f32, d_max: f32) -> f32 {
            let min_width = 0.03;
            let max_width = 0.12;
            if distance >= d_max {
                min_width
            } else {
                // Smoothly interpolate from min_width at d_max to max_width at 0.0
                let t = (d_max - distance) / d_max.max(0.001);
                let t = t.clamp(0.0, 1.0);
                min_width + (max_width - min_width) * t
            }
        }

        let mut zones = [
            (&self.front_sensors, front_distances, &mut self.front_snap_states, self.front_center),
            (&self.rear_sensors, rear_distances, &mut self.rear_snap_states, self.rear_center),
        ];

        let mut r_pulses = [0.0, 0.0];
        let pulse_period = 2.0; // seconds
        let normalized_pulse_time = (self.pulse_time % pulse_period) / pulse_period;

        for (z_idx, (sensors, distances, snap_states, center)) in zones.iter_mut().enumerate() {
            if sensors.len() < 2 || distances.is_empty() {
                continue;
            }

            let mut origins = vec![];
            let mut dirs = vec![];
            let mut raw_ds = vec![];

            for i in 0..sensors.len() {
                let sensor = sensors[i];
                let dist_idx = i.saturating_sub(1).min(distances.len() - 1);
                let dist = distances[dist_idx];

                let origin_3d = sensor * Vec4::new(0.0, 0.0, 0.0, 1.0);
                let origin = Vec2::new(origin_3d.x, origin_3d.z);

                let dir_3d = sensor * Vec4::new(0.0, 1.0, 0.0, 0.0);
                let mut direction = Vec2::new(dir_3d.x, dir_3d.z);
                if direction.length() > 0.0001 {
                    direction = direction.normalize();
                } else {
                    direction = Vec2::new(0.0, 1.0);
                }

                origins.push(origin);
                dirs.push(direction);
                raw_ds.push(dist);
            }

            let mut r_circle = 0.0_f32;
            let mut r_sensors_min = f32::MAX;
            for i in 0..sensors.len() {
                let p_limit = origins[i] + dirs[i] * BUBBLE_MAX_DIST;
                let r = (p_limit - *center).length();
                if r > r_circle {
                    r_circle = r;
                }
                let r_s = (origins[i] - *center).length();
                if r_s < r_sensors_min {
                    r_sensors_min = r_s;
                }
            }

            let r_start = r_sensors_min - 2.0 * pulse_front_dist;
            let r_end = r_circle + pulse_back_dist;
            r_pulses[z_idx] = r_start + normalized_pulse_time * (r_end - r_start);

            let mut base_angles = vec![];
            let mut dmaxs = vec![];
            let mut pxs = vec![];
            let mut pys = vec![];

            for i in 0..sensors.len() {
                let d_max = ray_circle_intersect(origins[i], dirs[i], *center, r_circle)
                    .unwrap_or(BUBBLE_MAX_DIST);
                let limit_p = origins[i] + dirs[i] * d_max;
                let mut theta = (limit_p.y - center.y).atan2(limit_p.x - center.x);

                if i > 0 {
                    let prev = base_angles[i - 1];
                    while theta < prev - std::f32::consts::PI {
                        theta += 2.0 * std::f32::consts::PI;
                    }
                    while theta > prev + std::f32::consts::PI {
                        theta -= 2.0 * std::f32::consts::PI;
                    }
                }

                base_angles.push(theta);
                dmaxs.push(d_max);

                let clamped_dist = raw_ds[i].min(d_max);
                let push_in_mag = d_max - clamped_dist;
                pxs.push(dirs[i].x * push_in_mag);
                pys.push(dirs[i].y * push_in_mag);
            }

            // Update snap states using intrusion difference
            for i in 0..sensors.len() - 1 {
                let dist_i = raw_ds[i];
                let dist_next = raw_ds[i + 1];
                let dmax_i = dmaxs[i];
                let dmax_next = dmaxs[i + 1];

                let intrusion_i = (dmax_i - dist_i).max(0.0);
                let intrusion_next = (dmax_next - dist_next).max(0.0);

                let target =
                    if (intrusion_i - intrusion_next).abs() > snap_threshold { 1.0 } else { 0.0 };

                let speed = if target == 0.0 { snap_join_speed } else { snap_break_speed };
                snap_states[i] += (target - snap_states[i]) * (dt * speed).min(1.0);
            }

            let n = sensors.len();
            let ts: Vec<f32> = (0..n).map(|i| i as f32).collect();

            let m_theta = compute_tangents(&ts, &base_angles);
            let m_px = compute_tangents(&ts, &pxs);
            let m_py = compute_tangents(&ts, &pys);
            let m_d = compute_tangents(&ts, &raw_ds);
            let m_dmax = compute_tangents(&ts, &dmaxs);

            struct PointData {
                p: Vec2,
                dist: f32,
                d_max: f32,
                theta: f32,
                opacity: f32,
            }

            let steps_per_segment = 40;
            let num_samples = (n - 1) * steps_per_segment + 1;
            let mut curve_points = Vec::with_capacity(num_samples);

            let lerp = |a: f32, b: f32, t: f32| a + (b - a) * t;
            let interp_and_snap = |t: f32,
                                   x0: f32,
                                   x1: f32,
                                   y0: f32,
                                   y1: f32,
                                   m0: f32,
                                   m1: f32,
                                   y0_s: f32,
                                   y1_s: f32,
                                   m0_s: f32,
                                   m1_s: f32,
                                   snap: f32|
             -> f32 {
                let val_n = hermite_interp(t, x0, x1, y0, y1, m0, m1);
                let val_s = hermite_interp(t, x0, x1, y0_s, y1_s, m0_s, m1_s);
                val_n + (val_s - val_n) * snap
            };
            for i in 0..num_samples {
                let t_val = (i as f32) / (steps_per_segment as f32);
                let mut idx = t_val.floor() as usize;
                if idx >= n - 1 {
                    idx = n - 2;
                }

                let snap = snap_states[idx];
                let t_rel = t_val - ts[idx]; // 0.0 to 1.0

                let mut opacity_multiplier = 1.0;

                // Fade absolute ends
                let end_fade_range = 0.5; // 0.5 segments
                if t_val < end_fade_range {
                    let f = t_val / end_fade_range;
                    opacity_multiplier *= f.powf(1.5);
                } else if t_val > (n as f32 - 1.0 - end_fade_range) {
                    let f = (n as f32 - 1.0 - t_val) / end_fade_range;
                    opacity_multiplier *= f.powf(1.5);
                }

                let snap_opacity = snap.powf(snap_opacity_power);
                if t_rel < 0.5 {
                    let f = t_rel / 0.5;
                    opacity_multiplier *= lerp(1.0, (1.0 - f).powf(1.5), snap_opacity);
                } else {
                    let f = (t_rel - 0.5) / 0.5;
                    opacity_multiplier *= lerp(1.0, f.powf(1.5), snap_opacity);
                }

                let (y0_s_theta, y1_s_theta, m0_s_theta, m1_s_theta) = if t_rel < 0.5 {
                    (base_angles[idx], base_angles[idx] + m_theta[idx], m_theta[idx], m_theta[idx])
                } else {
                    (
                        base_angles[idx + 1] - m_theta[idx + 1],
                        base_angles[idx + 1],
                        m_theta[idx + 1],
                        m_theta[idx + 1],
                    )
                };

                let (y0_s_px, y1_s_px, m0_s_px, m1_s_px) = if t_rel < 0.5 {
                    (pxs[idx], pxs[idx], m_px[idx], 0.0)
                } else {
                    (pxs[idx + 1], pxs[idx + 1], 0.0, m_px[idx + 1])
                };

                let (y0_s_py, y1_s_py, m0_s_py, m1_s_py) = if t_rel < 0.5 {
                    (pys[idx], pys[idx], m_py[idx], 0.0)
                } else {
                    (pys[idx + 1], pys[idx + 1], 0.0, m_py[idx + 1])
                };

                let (y0_s_d, y1_s_d, m0_s_d, m1_s_d) = if t_rel < 0.5 {
                    (raw_ds[idx], raw_ds[idx], m_d[idx], 0.0)
                } else {
                    (raw_ds[idx + 1], raw_ds[idx + 1], 0.0, m_d[idx + 1])
                };

                let (y0_s_dmax, y1_s_dmax, m0_s_dmax, m1_s_dmax) = if t_rel < 0.5 {
                    (dmaxs[idx], dmaxs[idx], m_dmax[idx], 0.0)
                } else {
                    (dmaxs[idx + 1], dmaxs[idx + 1], 0.0, m_dmax[idx + 1])
                };

                let theta = interp_and_snap(
                    t_val,
                    ts[idx],
                    ts[idx + 1],
                    base_angles[idx],
                    base_angles[idx + 1],
                    m_theta[idx],
                    m_theta[idx + 1],
                    y0_s_theta,
                    y1_s_theta,
                    m0_s_theta,
                    m1_s_theta,
                    snap,
                );
                let px = interp_and_snap(
                    t_val,
                    ts[idx],
                    ts[idx + 1],
                    pxs[idx],
                    pxs[idx + 1],
                    m_px[idx],
                    m_px[idx + 1],
                    y0_s_px,
                    y1_s_px,
                    m0_s_px,
                    m1_s_px,
                    snap,
                );
                let py = interp_and_snap(
                    t_val,
                    ts[idx],
                    ts[idx + 1],
                    pys[idx],
                    pys[idx + 1],
                    m_py[idx],
                    m_py[idx + 1],
                    y0_s_py,
                    y1_s_py,
                    m0_s_py,
                    m1_s_py,
                    snap,
                );
                let d = interp_and_snap(
                    t_val,
                    ts[idx],
                    ts[idx + 1],
                    raw_ds[idx],
                    raw_ds[idx + 1],
                    m_d[idx],
                    m_d[idx + 1],
                    y0_s_d,
                    y1_s_d,
                    m0_s_d,
                    m1_s_d,
                    snap,
                );
                let dmax = interp_and_snap(
                    t_val,
                    ts[idx],
                    ts[idx + 1],
                    dmaxs[idx],
                    dmaxs[idx + 1],
                    m_dmax[idx],
                    m_dmax[idx + 1],
                    y0_s_dmax,
                    y1_s_dmax,
                    m0_s_dmax,
                    m1_s_dmax,
                    snap,
                );

                let base_p = *center + Vec2::new(r_circle * theta.cos(), r_circle * theta.sin());
                let p = base_p - Vec2::new(px, py);

                curve_points.push(PointData {
                    p,
                    dist: d,
                    d_max: dmax,
                    theta,
                    opacity: opacity_multiplier,
                });
            }

            let mut tangents = Vec::with_capacity(curve_points.len());
            for i in 0..curve_points.len() {
                let t_val = (i as f32) / (steps_per_segment as f32);
                let seg_idx = t_val.floor() as usize;
                let t_rel = t_val - (seg_idx as f32);
                let snap = if seg_idx < n - 1 { snap_states[seg_idx] } else { 0.0 };

                let mut prev = if i == 0 { 0 } else { i - 1 };
                let mut next = if i == curve_points.len() - 1 { i } else { i + 1 };

                // If we are at the break point, don't look across it.
                if snap > 0.01 {
                    // Sample at 0.5 (break point) is used by the Right side.
                    // Sample at 0.5 - 1/steps (just before break) is the end of Left side.
                    if t_rel == 0.5 {
                        prev = i;
                    } else if (i + 1) % steps_per_segment == steps_per_segment / 2 + 1 {
                        next = i;
                    }
                }

                let mut tangent = curve_points[next].p - curve_points[prev].p;
                if tangent.length() > 1e-4 {
                    tangent = tangent.normalize();
                } else {
                    tangent = Vec2::new(-curve_points[i].theta.sin(), curve_points[i].theta.cos());
                }
                tangents.push(tangent);
            }

            // Fill geometry
            for (idx, pd) in curve_points.iter().enumerate() {
                let p_outer =
                    *center + Vec2::new(r_circle * pd.theta.cos(), r_circle * pd.theta.sin());

                let clamped_dist = pd.dist.min(pd.d_max);

                let c1 = spline_color(pd.dist, fill_opacity(clamped_dist, pd.d_max) * pd.opacity);
                let c2 = spline_color(pd.dist, 0.0);

                let v_inner = model::Vertex {
                    position: [pd.p.x, 0.0, -pd.p.y],
                    normal: [0.0, 1.0, 0.0],
                    color_0: c1,
                    tex_coord_0: [1.0, 0.0],
                    ..model::Vertex::default()
                };
                let v_outer = model::Vertex {
                    position: [p_outer.x, 0.0, -p_outer.y],
                    normal: [0.0, 1.0, 0.0],
                    color_0: c2,
                    tex_coord_0: [1.0, 0.0],
                    ..model::Vertex::default()
                };

                let v_idx = geometry_vertices.len() as u32;
                geometry_vertices.push(v_inner);
                geometry_vertices.push(v_outer);

                if idx > 0 {
                    let snap = snap_states[(idx - 1) / steps_per_segment];
                    let t_rel = ((idx - 1) % steps_per_segment) as f32 / (steps_per_segment as f32);
                    let crossing_break = snap > 0.01
                        && t_rel < 0.5
                        && ((idx % steps_per_segment) as f32 / (steps_per_segment as f32)) >= 0.5;

                    if !crossing_break {
                        geometry_indices.extend_from_slice(&[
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

            // Line geometry
            for (idx, pd) in curve_points.iter().enumerate() {
                let tangent = tangents[idx];
                let normal = Vec2::new(-tangent.y, tangent.x);

                let width = line_width(pd.dist, pd.d_max);

                let p_left = pd.p + normal * (width / 2.0);
                let p_right = pd.p - normal * (width / 2.0);

                let color = spline_color(pd.dist, 1.0 * pd.opacity.powi(2));

                let v_left = model::Vertex {
                    position: [p_left.x, 0.001, -p_left.y],
                    normal: [0.0, 1.0, 0.0],
                    color_0: color,
                    tex_coord_0: [0.0, 0.0],
                    ..model::Vertex::default()
                };
                let v_right = model::Vertex {
                    position: [p_right.x, 0.001, -p_right.y],
                    normal: [0.0, 1.0, 0.0],
                    color_0: color,
                    tex_coord_0: [0.0, 0.0],
                    ..model::Vertex::default()
                };

                let v_idx = geometry_vertices.len() as u32;
                geometry_vertices.push(v_left);
                geometry_vertices.push(v_right);

                if idx > 0 {
                    let snap = snap_states[(idx - 1) / steps_per_segment];
                    let t_rel = ((idx - 1) % steps_per_segment) as f32 / (steps_per_segment as f32);
                    let crossing_break = snap > 0.01
                        && t_rel < 0.5
                        && ((idx % steps_per_segment) as f32 / (steps_per_segment as f32)) >= 0.5;

                    if !crossing_break {
                        geometry_indices.extend_from_slice(&[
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

        self.shader.uniforms = std::borrow::Cow::Owned(vec![
            model::Uniform::ModelMatrix,
            model::Uniform::ViewProjectionMatrix,
            model::Uniform::UniformVec2(
                "u_FrontPulseCenter".into(),
                [self.front_center.x, -self.front_center.y],
            ),
            model::Uniform::UniformFloat("u_FrontPulseRadius".into(), r_pulses[0]),
            model::Uniform::UniformVec2(
                "u_RearPulseCenter".into(),
                [self.rear_center.x, -self.rear_center.y],
            ),
            model::Uniform::UniformFloat("u_RearPulseRadius".into(), r_pulses[1]),
            model::Uniform::UniformFloat("u_PulseBackDist".into(), pulse_back_dist),
            model::Uniform::UniformFloat("u_PulseFrontDist".into(), pulse_front_dist),
            model::Uniform::UniformFloat("u_PulsePeak".into(), pulse_peak),
            model::Uniform::UniformFloat("u_PulseDip".into(), pulse_dip),
        ]);
        renderer.update_geometry(
            &mut self.geometry,
            &geometry_vertices,
            &geometry_indices,
            &[RenderGeometryPrimitive {
                index_offset: 0,
                count: geometry_indices.len(),
                shader: self.shader.clone(),
                material_name: None,
            }],
        );
    }
}
