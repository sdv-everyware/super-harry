/*
 * Copyright (C) 2026 The Android Open Source Project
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

use crate::vector::VectorImage;
use har_types::resources::{RawImageData, ResourceManagerError, ResourceToken};
use std::sync::mpsc::Sender;
use std::sync::Arc;

/// Represents a generic resource, which can be either a raster image or a vector graphic.
#[derive(Clone, Debug, PartialEq)]
pub enum Resource {
    /// A raster (bitmap) image.
    Raster(Arc<RawImageData>),
    /// A vector image.
    Vector(Arc<VectorImage>),
}

impl Default for Resource {
    fn default() -> Self {
        Resource::Raster(Arc::new(RawImageData::default()))
    }
}

/// Messages used to communicate with the `ResourceManager`.
#[derive(Debug, Clone)]
pub enum ResourceManagerMessage {
    /// A request to load new data. It includes the data and a sender channel for the response.
    Load(Resource, Sender<Result<ResourceToken, ResourceManagerError>>),
    /// A request to update an existing resource. It includes the token of the resource to update,
    /// the new data.
    Update(ResourceToken, Resource),
}
