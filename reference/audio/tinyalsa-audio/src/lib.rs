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

//! This crate provides an implementation of the audio API using the tinyalsa library.

mod mixer;
mod tinyalsa_audio_api;
mod tinyalsa_audio_device;

/// This module contains the implementation of the audio API using the tinyalsa library.
pub mod tinyalsa_channel_extrapolating_api;
mod tinyalsa_config_parser;
mod tinyalsa_config_validation;

pub use tinyalsa_audio_api::TinyalsaAudioApi;
pub use tinyalsa_audio_api::TinyalsaFlushCompletionToken;
pub use tinyalsa_audio_api::TinyalsaPlaybackMetadata;
pub use tinyalsa_audio_device::TinyalsaAudioDevice;
pub use tinyalsa_config_validation::validate_config;
