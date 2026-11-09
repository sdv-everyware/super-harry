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

use std::time::Duration;

/// Linear interpolation
pub trait Lerp {
    /// Interpolates between self and `target` using a parameter `t` in [0.0, 1.0].
    fn lerp(self, target: Self, t: f32) -> Self;
}

impl Lerp for f32 {
    #[inline]
    fn lerp(self, target: f32, t: f32) -> f32 {
        self + (target - self) * t
    }
}

/// Exponential decay smoothly approaches a target over time.
///
/// `current`: the starting value
/// `target`: the target value to approach
/// `decay_rate`: how fast to decay (larger = faster approach)
/// `dt`: time delta
#[inline]
pub fn exponential_decay(current: f32, target: f32, decay_rate: f32, dt: Duration) -> f32 {
    let t = 1.0 - (-decay_rate * dt.as_secs_f32()).exp();
    current.lerp(target, t)
}

/// A simple 1D Kalman Filter for smoothing noisy signals and predicting forward.
/// Useful for dead-reckoning variables like position when only speed is known,
/// or smoothing noisy sensor measurements.
#[derive(Debug, Clone, Copy)]
pub struct KalmanFilter1D {
    /// The estimated state (e.g. position)
    pub state: f32,
    /// The estimated uncertainty/variance of the state
    pub covariance: f32,
    /// Process noise variance (how much the system changes over time inherently)
    pub process_noise: f32,
    /// Measurement noise variance (how noisy the sensor is)
    pub measurement_noise: f32,
}

impl KalmanFilter1D {
    /// Creates a new 1D Kalman Filter with initial state and tuning parameters.
    pub fn new(
        initial_state: f32,
        initial_covariance: f32,
        process_noise: f32,
        measurement_noise: f32,
    ) -> Self {
        Self {
            state: initial_state,
            covariance: initial_covariance,
            process_noise,
            measurement_noise,
        }
    }

    /// Predict the next state.
    /// `control_input` could be velocity * dt.
    pub fn predict(&mut self, control_input: f32) {
        self.state += control_input;
        self.covariance += self.process_noise;
    }

    /// Update the state estimate with a new measurement.
    pub fn update(&mut self, measurement: f32) {
        // Kalman gain
        let k = self.covariance / (self.covariance + self.measurement_noise);

        // Update state
        self.state += k * (measurement - self.state);

        // Update covariance
        self.covariance *= 1.0 - k;
    }
}

/// Evaluates a cubic polynomial `y = c0 + c1*x + c2*x^2 + c3*x^3` over 100 steps.
/// Returns a Vec of (lateral_offset, longitudinal_distance) pairs.
pub fn eval_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(100);
    for i in 0..100 {
        let x = (i as f32) / 3.0;
        let y = c0 + c1 * x + c2 * x * x + c3 * x * x * x;
        out.push((y, x)); // (lateral, longitudinal)
    }
    out
}

/// Evaluates a single point on a cubic polynomial `y = c0 + c1*x + c2*x^2 + c3*x^3`.
pub fn sample_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32, x: f32) -> f32 {
    c0 + c1 * x + c2 * x * x + c3 * x * x * x
}

/// Calculates the heading angle (in radians) at a given point `x` on a cubic polynomial.
/// Derived from the gradient/derivative `dy/dx = c1 + 2*c2*x + 3*c3*x^2`.
pub fn sample_cubic_poly_angle(_c0: f32, c1: f32, c2: f32, c3: f32, x: f32) -> f32 {
    let gradient = c1 + 2.0 * c2 * x + 3.0 * c3 * x * x;
    gradient.atan()
}

/// Evaluates a cubic polynomial representing a lane change.
/// Incorporates an S-curve offset `d` injected into the middle of the spline.
pub fn lane_change_cubic_poly(c0: f32, c1: f32, c2: f32, c3: f32, d: f32) -> Vec<(f32, f32)> {
    let mut out = Vec::with_capacity(100);
    for i in 0..100 {
        let x = (i as f32) / 3.0;
        let y0 = c0 + c1 * x + c2 * x * x + c3 * x * x * x;
        let s_curve_progress = if i < 25 {
            0.0
        } else if i > 75 {
            1.0
        } else {
            (i as f32 - 25.0) / 50.0
        };
        let amount = (s_curve_progress * std::f32::consts::PI / 2.0).sin();
        out.push((y0 + amount * amount * amount * d, x));
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_lerp() {
        assert_eq!(0.0_f32.lerp(10.0, 0.5), 5.0);
        assert_eq!(5.0_f32.lerp(10.0, 0.0), 5.0);
        assert_eq!(5.0_f32.lerp(10.0, 1.0), 10.0);
        // Test extrapolation
        assert_eq!(0.0_f32.lerp(10.0, 2.0), 20.0);
    }

    #[test]
    fn test_exponential_decay() {
        let current = 0.0;
        let target = 100.0;
        let decay = 1.0;

        let half_sec = exponential_decay(current, target, decay, Duration::from_secs_f32(0.5));
        assert!(half_sec > 0.0 && half_sec < 50.0); // Not completely linear, approaches target

        let ten_secs = exponential_decay(current, target, decay, Duration::from_secs_f32(10.0));
        assert!(ten_secs > 99.0); // Should be very close to target after 10s of decay rate 1.0
    }

    #[test]
    fn test_kalman_filter() {
        let mut filter = KalmanFilter1D::new(0.0, 1.0, 0.1, 0.5);

        filter.predict(1.0);
        assert_eq!(filter.state, 1.0); // Prediction just adds control input
        assert_eq!(filter.covariance, 1.1); // Covariance increases by process noise

        // We measure 2.0. The filter should trust the measurement somewhat (covariance = 1.1, measurement noise = 0.5)
        // so it should move towards 2.0.
        filter.update(2.0);
        assert!(filter.state > 1.0 && filter.state < 2.0);
        assert!(filter.covariance < 1.1); // Covariance drops after an update
    }

    #[test]
    fn test_sample_cubic_poly() {
        // y = 5.0 + 2.0x + 0.5x^2 + 0.1x^3
        // at x = 0.0, y = 5.0
        assert_eq!(sample_cubic_poly(5.0, 2.0, 0.5, 0.1, 0.0), 5.0);
        // at x = 2.0, y = 5.0 + 4.0 + 2.0 + 0.8 = 11.8
        assert_eq!(sample_cubic_poly(5.0, 2.0, 0.5, 0.1, 2.0), 11.8);
    }

    #[test]
    fn test_eval_cubic_poly() {
        let points = eval_cubic_poly(5.0, 2.0, 0.0, 0.0);
        assert_eq!(points.len(), 100);

        // First point should be x=0, y=5
        assert_eq!(points[0], (5.0, 0.0));

        // Final point should be x=33.0 (i.e. 99/3), y=5 + 2*33 = 71
        assert_eq!(points[99], (71.0, 33.0));
    }

    #[test]
    fn test_sample_cubic_poly_angle() {
        // Linear equation: y = 0.0 + 1.0x
        // Gradient dy/dx is a constant 1.0.
        // atan(1.0) = PI / 4 = 45 degrees.
        let angle = sample_cubic_poly_angle(0.0, 1.0, 0.0, 0.0, 50.0);
        assert_eq!(angle, std::f32::consts::PI / 4.0);

        // Flat equation: y = 5.0
        // Gradient dy/dx is 0.0.
        // atan(0.0) = 0.0.
        let angle_flat = sample_cubic_poly_angle(5.0, 0.0, 0.0, 0.0, 50.0);
        assert_eq!(angle_flat, 0.0);
    }

    #[test]
    fn test_lane_change_cubic_poly() {
        // Test lane change S-curve mechanics
        let points = lane_change_cubic_poly(0.0, 0.0, 0.0, 0.0, 3.0); // 3-meter lane change right

        // At i=0 (progress=0), offset should be 0.0
        assert_eq!(points[0].0, 0.0);

        // At i=50 (progress=0.5), sin(pi/4) = sqrt(0.5). Cubed is ~0.3535. Total is 3 * 0.3535 ~ 1.0606
        let mid_amount = (std::f32::consts::PI / 4.0).sin();
        let expected_mid = mid_amount * mid_amount * mid_amount * 3.0;
        assert!((points[50].0 - expected_mid).abs() < 0.001);

        // At i=99 (progress=1.0), sin(pi/2) = 1.0. Total is 3.0.
        assert_eq!(points[99].0, 3.0);
    }
}
