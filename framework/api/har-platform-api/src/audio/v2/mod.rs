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

/// Defines the core Platform Abstraction Layer (PAL) API for audio playback.
pub mod audio_api;
/// Defines the factory for creating platform-specific audio API implementations.
mod audio_api_factory;
/// Defines the `AudioDevice` and `AudioDeviceId` types.
mod audio_device;
/// Defines PCM audio formats and related utilities.
mod pcm_format;
/// Defines audio spatialization settings.
mod spatialization;
/// Defines audio volume representation (in millibels).
mod volume;

// Public members
pub use audio_api::AcceptedBytes;
pub use audio_api::AudioApi;
pub use audio_api::PlaybackMode;
pub use audio_api_factory::AudioApiFactory;
pub use audio_api_factory::AudioBus;
pub use audio_device::AudioDevice;
pub use audio_device::AudioDeviceId;
pub use pcm_format::AmplificationProvider;
pub use pcm_format::PcmFormat;
pub use spatialization::Spatialization;
pub use volume::VolumeMillibel;
