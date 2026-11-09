// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use std::fmt;
use std::sync::mpsc::Sender;
use std::sync::{mpsc, Arc};

/// A unique identifier for an item in the Arena.
/// Contains the index in the vector and the generation of that slot.
/// The `generation` is incremented each time a resource is allocated at a specific `index`.
/// This helps to distinguish between different resources that might occupy the same index
/// over time, preventing issues with stale tokens.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub struct ResourceToken {
    index: usize,
    generation: u64,
}

impl ResourceToken {
    /// Returns the string representation of the image key.
    pub fn to_image_key(&self) -> String {
        format!("res-{:?}-{:?}", self.index, self.generation)
    }
}

impl ResourceToken {
    /// Creates a new `ResourceToken`.
    pub fn new(index: usize, generation: u64) -> Self {
        Self { index, generation }
    }

    /// Returns the index within the resource storage where this resource is located.
    pub fn index(&self) -> usize {
        self.index
    }

    /// Returns the generation number of the resource. This number is incremented
    /// each time a new resource is placed at the `index`. It ensures that a
    /// `ResourceToken` uniquely identifies a specific instance of a resource,
    /// even if the underlying index has been reused after a previous resource
    /// was deallocated.
    pub fn generation(&self) -> u64 {
        self.generation
    }
}

impl fmt::Debug for ResourceToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Id({}v{})", self.index, self.generation)
    }
}

/// Messages used to communicate with the `ResourceManager`.
#[derive(Debug, Clone)]
pub enum ResourceManagerMessage {
    /// A request to load new data. It includes the data and a sender channel for the response.
    Load(RawImageData, Sender<Result<ResourceToken, ResourceManagerError>>),
    /// A request to update an existing resource. It includes the token of the resource to update,
    /// the new data.
    Update(ResourceToken, RawImageData),
}

/// A structure that represents an image source
#[derive(Clone, PartialEq, Default)]
pub struct RawImageData {
    /// The buffer containing image data
    pub data: Arc<Vec<u8>>,
    /// The width of an image
    pub width: u32,
    /// The height of an image
    pub height: u32,
}

impl RawImageData {
    /// Creates a new `RawImageData` from a vector of bytes.
    pub fn new(data: Vec<u8>, width: u32, height: u32) -> Self {
        Self::from_arc_data(data.into(), width, height)
    }

    /// Creates a new `RawImageData` from an `Arc<Vec<u8>>`.
    pub fn from_arc_data(data: Arc<Vec<u8>>, width: u32, height: u32) -> Self {
        Self { data, width, height }
    }
}

impl fmt::Debug for RawImageData {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        // Get the size (length) of the data vector
        let data_size = self.data.len();

        // Use the Formatter to construct the debug output.
        // We only print the struct name and the size of the 'data' field.
        f.debug_struct("RawImageData")
            .field("width", &self.width)
            .field("height", &self.height)
            .field("data_size", &data_size)
            .finish()
    }
}

/// `ResourceManagerError` defines the set of errors that can occur within the resource manager.
#[derive(Debug)]
pub enum ResourceManagerError {
    /// An error occurred while sending a message to the resource manager. This indicates that the channel is unrecoverably broken.
    SendError(String),
    /// An error occurred while receiving a response from the resource manager. This indicates that the channel is unrecoverably broken.
    RecvError(mpsc::RecvError),
    /// The provided `ResourceToken` is not valid or does not correspond to any loaded resource.
    InvalidToken(ResourceToken),
    /// When processing fails
    InternalError(String),
}

impl std::fmt::Display for ResourceManagerError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ResourceManagerError::SendError(e) => write!(f, "SendError: {}", e),
            ResourceManagerError::RecvError(e) => write!(f, "RecvError: {}", e),
            ResourceManagerError::InvalidToken(token) => {
                write!(f, "Invalid token id: {:?}", token)
            }
            ResourceManagerError::InternalError(e) => write!(f, "Internal error: {e}"),
        }
    }
}

impl std::error::Error for ResourceManagerError {}

impl From<mpsc::RecvError> for ResourceManagerError {
    fn from(error: mpsc::RecvError) -> Self {
        ResourceManagerError::RecvError(error)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_resource_token_new_and_getters() {
        let token = ResourceToken::new(10, 5);
        assert_eq!(token.index(), 10);
        assert_eq!(token.generation(), 5);
    }

    #[test]
    fn test_resource_token_to_image_key() {
        let token = ResourceToken::new(1, 2);
        assert_eq!(token.to_image_key(), "res-1-2");
    }

    #[test]
    fn test_resource_token_debug_fmt() {
        let token = ResourceToken::new(3, 4);
        assert_eq!(format!("{:?}", token), "Id(3v4)");
    }

    #[test]
    fn test_raw_image_data_new() {
        let data = vec![1, 2, 3, 4];
        let image_data = RawImageData::new(data.clone(), 2, 2);
        assert_eq!(*image_data.data, data);
        assert_eq!(image_data.width, 2);
        assert_eq!(image_data.height, 2);
    }

    #[test]
    fn test_raw_image_data_from_arc() {
        let data = Arc::new(vec![5, 6, 7, 8]);
        let image_data = RawImageData::from_arc_data(data.clone(), 2, 2);
        assert_eq!(image_data.data, data);
    }

    #[test]
    fn test_resource_manager_error_display() {
        let err = ResourceManagerError::SendError("channel closed".to_string());
        assert_eq!(format!("{}", err), "SendError: channel closed");

        let token = ResourceToken::new(0, 0);
        let err = ResourceManagerError::InvalidToken(token);
        assert_eq!(format!("{}", err), "Invalid token id: Id(0v0)");

        let err = ResourceManagerError::InternalError("oops".to_string());
        assert_eq!(format!("{}", err), "Internal error: oops");
    }
}
