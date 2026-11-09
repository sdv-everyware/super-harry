# Harry Animation Engine Core

This crate provides the core building blocks and abstractions for creating and
managing animations within the Harry framework and related Display Safety
components.

## Overview

`harry-animation` offers a generic way to animate values over time. It defines
concepts like animated values, interpolators, keyframe animations, and smoothing
functions. This allows other crates (like `squoosh`) to build more specialized
animation systems on top of this foundation.

## Key Components

- **`animated_value::AnimatedValue<V, I>`**: This is a central struct. It
  represents a value of type `V` that changes over time based on an interpolator
  of type `I`.

  - `V`: The type of the value being animated (e.g., a float, a color, a complex
    struct like `SquooshViewParams`).
  - `I`: A type that implements the `Interpolator<V>` trait, defining how to
    interpolate between two values of type `V`.
  - It manages the animation's start and end values, duration, current progress,
    and whether it's running, paused, or finished.

- **`api::Interpolator<V>` Trait**: Defines the contract for interpolators. An
  interpolator must provide a method to compute an intermediate value of type
  `V` given a start value, an end value, and a progress factor (typically
  between 0.0 and 1.0).

- **`api::Animation` Trait**: Defines a common interface for different types of
  animations, allowing them to be started, stopped, paused, resumed, and updated
  (ticked).

- **`key_frame_animation::KeyFrameAnimation<V, I>`**: Implements an animation
  that proceeds through a series of defined keyframes. Each keyframe specifies a
  value and the time at which that value should be reached. The animation
  interpolates between these keyframes.

- **`smooth_animation::SmoothAnimation<V, I>`**: Likely implements an animation
  that smoothly transitions a value towards a target, potentially using a
  spring-like or easing function for a more natural feel rather than linear
  interpolation. It might continuously adjust to a moving target value.

- **`animations` Module**: Could contain collections or managers for multiple
  `AnimatedValue` instances, or predefined animation curves/easing functions.

## How it Works

1. **Define Value and Interpolator**: The type of value to be animated (`V`) is
   chosen, and an `Interpolator<V>` is provided or implemented for that type.
1. **Create Animation Object**: An instance of `AnimatedValue` is created, and
   it can be used with either `KeyFrameAnimation` or `SmoothAnimation` depending
   on the desired animation type. The animation object is created with the
   necessary parameters (start/end values, duration, keyframes, target value,
   etc.).
1. **Animation Loop**: In an update loop:
   - The animation object's `tick()` or `update()` method is called with the
     elapsed time.
   - The animation object calculates its current progress.
   - It uses its interpolator to determine the current value of `V`.
1. **Use Animated Value**: The current value obtained from the animation object
   is then used to update the properties of a UI element or any other animatable
   entity.

## Usage

This crate provides the low-level animation primitives. Higher-level animation
systems, like `squoosh` (which animates `SquooshViewParams`), use
`AnimatedValue` and custom interpolators to achieve their effects.

**Conceptual Example (using `AnimatedValue`):**

```rust
use harry_animation::animated_value::AnimatedValue;
use harry_animation::api::Interpolator;

// Assume a simple float interpolator
struct FloatInterpolator;
impl Interpolator<f32> for FloatInterpolator {
    fn interpolate(&self, start: &f32, end: &f32, progress: f32) -> f32 {
        start + (end - start) * progress
    }
}

// Create an animation for a float value from 0.0 to 100.0 over 1 second
// let mut animation = AnimatedValue::new(0.0, 100.0, std::time::Duration::from_secs(1), FloatInterpolator);
// animation.start();

// In an update loop:
// let elapsed_time_since_last_frame = ...;
// animation.tick(elapsed_time_since_last_frame);
// let current_value = animation.value();
// Use current_value to update something
```

`harry-animation` is essential for creating dynamic and engaging user interfaces
by providing a flexible and extensible core for all animation tasks.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
