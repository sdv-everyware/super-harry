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

//! HAR Audio crate provides a framework for managing and playing audio streams,
//! including features like audio stream construction, playback control, and
//! audio asset handling.
//!
mod audio_manager;
mod pcm_data;
mod playback;
mod stream;
mod utils;

/// Module for loading and managing audio assets.
pub mod assets;
/// Metadata definitions for audio streams.
pub mod metadata;

pub use audio_manager::AudioManager;
pub use audio_manager::AudioManagerConfig;
pub use audio_manager::AudioManagerHealthReport;
pub use audio_manager::PlaybackResult;
pub use playback::health;
pub use playback::FadeOutConfig;
pub use stream::stream_behaviors;
pub use stream::stream_builder;
pub use stream::stream_controller;
pub use stream::stream_events;
pub use stream::AudioStream;
pub use stream::AudioStreamMetadata;

/// Testing utilities for this crate.
#[cfg(test)]
pub mod testing;
