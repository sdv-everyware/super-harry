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

use std::f32::consts::PI;
use std::time::Duration;

/// A critically damped spring for smooth, physically-based animations.
/// It approaches the target smoothly without overshooting, making it
/// perfect for UI elements and camera movements.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Spring {
    /// The current calculated value of the spring.
    pub value: f32,
    /// The current velocity of the spring's movement.
    pub velocity: f32,
    /// The desired target value the spring is moving towards.
    pub target: f32,
    /// Tension determines the stiffness of the spring (higher = faster)
    pub tension: f32,
    /// Friction dampens the movement (critically damped when friction = 2 * sqrt(tension))
    pub friction: f32,
}

impl Spring {
    /// Initializes a new spring at a specific value with given tension and friction.
    pub fn new(initial_value: f32, tension: f32, friction: f32) -> Self {
        Self { value: initial_value, velocity: 0.0, target: initial_value, tension, friction }
    }

    /// Creates a critically damped spring that reaches its target smoothly in roughly `duration` seconds.
    pub fn critically_damped(initial_value: f32, duration: f32) -> Self {
        // A common heuristic for critical damping based on duration:
        // omega = 2 * PI / duration
        // tension = omega^2
        // friction = 2 * omega
        let omega = 2.0 * PI / duration.max(0.001);
        Self::new(initial_value, omega * omega, 2.0 * omega)
    }

    /// Updates the spring's target destination without changing its current momentum.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Update the spring's state over `dt` time.
    /// Uses a simple implicit Euler integration for stability.
    pub fn update(&mut self, dt: Duration) -> f32 {
        let dt = dt.as_secs_f32();
        if dt <= 0.0 {
            return self.value;
        }

        // Implicit Euler for unconditionally stable spring
        let friction_term = 1.0 + self.friction * dt;
        let tension_term = self.tension * dt * dt;
        let denominator = friction_term + tension_term;

        let new_velocity =
            (self.velocity + self.tension * dt * (self.target - self.value)) / denominator;
        let new_value = self.value + new_velocity * dt;

        self.velocity = new_velocity;
        self.value = new_value;

        self.value
    }
}

/// A simple linear or eased animation value that reaches a target over a fixed duration.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct AnimationValue {
    /// The current transient value.
    pub value: f32,
    /// The final destination value.
    pub target: f32,
    /// Speed in units per second (always positive).
    pub speed: f32,
}

impl AnimationValue {
    /// Creates a new linear animator starting at `initial_value` moving at `speed`.
    pub fn new(initial_value: f32, speed: f32) -> Self {
        Self { value: initial_value, target: initial_value, speed: speed.abs() }
    }

    /// Updates the target destination value.
    pub fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    /// Steps the animation forward by `dt` and returns the new value.
    pub fn update(&mut self, dt: Duration) -> f32 {
        if self.value == self.target {
            return self.value;
        }

        let delta = self.target - self.value;
        let step = self.speed * dt.as_secs_f32();

        if delta.abs() <= step {
            self.value = self.target;
        } else {
            self.value += step * delta.signum();
        }

        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn test_spring_new_and_set_target() {
        let mut s = Spring::new(10.0, 100.0, 20.0);
        assert_eq!(s.value, 10.0);
        assert_eq!(s.target, 10.0);
        assert_eq!(s.velocity, 0.0);
        assert_eq!(s.tension, 100.0);
        assert_eq!(s.friction, 20.0);

        s.set_target(20.0);
        assert_eq!(s.target, 20.0);
    }

    #[test]
    fn test_spring_critically_damped() {
        let s = Spring::critically_damped(0.0, 1.0);
        assert_eq!(s.value, 0.0);
        assert!(s.tension > 0.0);
        assert!(s.friction > 0.0);

        let s_min = Spring::critically_damped(0.0, -1.0);
        // Will use max(0.001)
        assert!(s_min.tension > s.tension);
    }

    #[test]
    fn test_spring_update_zero_dt() {
        let mut s = Spring::new(0.0, 100.0, 20.0);
        s.set_target(10.0);
        let v = s.update(Duration::from_secs(0));
        assert_eq!(v, 0.0);
        assert_eq!(s.value, 0.0);
        assert_eq!(s.velocity, 0.0);
    }

    #[test]
    fn test_spring_update_approaches_target() {
        let mut s = Spring::new(0.0, 100.0, 20.0);
        s.set_target(10.0);
        let dt = Duration::from_millis(16);
        for _ in 0..100 {
            s.update(dt);
        }
        assert!((s.value - 10.0).abs() < 0.1);
        assert!(s.velocity.abs() < 0.1);
    }

    #[test]
    fn test_animation_value_new_and_set_target() {
        let mut a = AnimationValue::new(5.0, -2.0); // should abs speed
        assert_eq!(a.value, 5.0);
        assert_eq!(a.target, 5.0);
        assert_eq!(a.speed, 2.0);

        a.set_target(10.0);
        assert_eq!(a.target, 10.0);
    }

    #[test]
    fn test_animation_value_update() {
        let mut a = AnimationValue::new(0.0, 10.0);
        a.set_target(5.0);

        // Step 1: Moves by 10.0 * 0.1 = 1.0
        let val1 = a.update(Duration::from_millis(100));
        assert_eq!(val1, 1.0);
        assert_eq!(a.value, 1.0);

        // Step 2: Moves to exactly target if delta < step
        let val2 = a.update(Duration::from_secs(1)); // 10.0 * 1.0 = 10.0 > 4.0
        assert_eq!(val2, 5.0);
        assert_eq!(a.value, 5.0);

        // Step 3: Returns target if already there
        let val3 = a.update(Duration::from_secs(1));
        assert_eq!(val3, 5.0);
        assert_eq!(a.value, 5.0);

        // Step 4: Moves backwards
        a.set_target(0.0);
        let val4 = a.update(Duration::from_millis(100));
        assert_eq!(val4, 4.0);
        assert_eq!(a.value, 4.0);
    }
}
