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

/// Defines the core `AudioAsset` trait and related types for managing audio assets.
mod audio_asset;

/// Contains concrete implementations of the `AudioAsset` trait.
///
/// This module includes implementations for loading and handling different
/// audio asset formats, such as WAV files or synthesized audio like sine waves.
pub mod impls;

/// Re-exports the public API from the audio_asset module.
pub use audio_asset::AssetControlKeyFrame;
/// Data chunk for audio asset.
pub use audio_asset::AssetDataChunk;
/// Format of the data chunk.
pub use audio_asset::AssetDataFormat;
/// Trait defining the interface for an audio asset.
pub use audio_asset::AudioAsset;
/// Unique identifier for an audio asset.
pub use audio_asset::AudioAssetId;
