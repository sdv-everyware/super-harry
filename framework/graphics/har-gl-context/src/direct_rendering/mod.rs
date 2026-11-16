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

pub(crate) mod har_direct_rendering_context;
pub(crate) mod kms;
pub(crate) mod scanout;
#[cfg(feature = "wayland")]
pub(crate) mod zone_plane;

pub mod drm_card;

pub use har_direct_rendering_context::HarDirectRenderingContext;
pub use scanout::set_scanout_listener;
pub use scanout::MergedCommit;
pub use scanout::ScanoutListener;
pub use scanout::ScanoutPlane;
