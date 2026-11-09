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

//! This crate contains protobuf definitions for i18n related messages.
//! The proto definitions are built by a separate build script, and then included here.

#[cfg(soong)]
pub use i18n_protos_proto::locale_resources;

#[cfg(not(soong))]
include!(concat!(env!("OUT_DIR"), "/mod.rs"));

/// I18n related protobuf serialization utilities.
pub mod serialization;
