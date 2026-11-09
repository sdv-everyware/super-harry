/*
 * Copyright (C) 2025 The Android Open Source Project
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

//! This crate provides animation functionalities, including managing animated values,
//! defining different types of animations (keyframe, smooth), and a public API
//! for interacting with the animation system.

/// Manages animated values and their updates over time.
pub mod animated_value;

/// Contains definitions for various types of animations.
pub mod animations;

/// Public API for creating and controlling animations.
pub mod api;

/// Implements animations based on discrete keyframes.
pub mod key_frame_animation;

/// Implements smooth, time-based animations with easing functions.
pub mod smooth_animation;
