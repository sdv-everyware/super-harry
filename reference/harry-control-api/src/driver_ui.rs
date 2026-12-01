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

//! Defines the DriverUI API for Harry, the reference implementation.
//!
//! This module contains the data structures and traits that define the DriverUI API.

/// The maximum allowed document size to send/receive.
pub const MAX_DOCUMENT_SIZE: usize = 1024 * 1024 * 100;

/// The source of the heartbeat.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum HeartbeatSource {
    /// The source is unknown.
    SourceUnknown = 0,
    /// The source is Android.
    SourceAndroid = 1,
    /// The source is the instrument cluster.
    SourceInstrumentCluster = 2,
    /// The source is the camera service.
    SourceCameraService = 3,
}

/// The heartbeat request.
#[derive(Clone, Debug, PartialEq)]
pub struct HeartbeatRequest {
    /// The system uptime in millis.
    pub uptime: u64,
    /// The source of the heartbeat.
    pub source: HeartbeatSource,
}

/// The status of the heartbeat response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum HeartbeatResponseStatus {
    /// The status is unknown.
    #[default]
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is processing error.
    StatusProcessingError = 2,
}

/// The heartbeat response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct HeartbeatResponse {
    /// The status of the heartbeat response.
    pub status: HeartbeatResponseStatus,
}

/// The document switched request.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentSwitchedRequest {
    /// The document ID.
    pub document_id: String,
}

/// The status of the document switched response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum DocumentSwitchedResponseStatus {
    /// The status is unknown.
    #[default]
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is processing error.
    StatusProcessingError = 2,
}

/// The document switched response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocumentSwitchedResponse {
    /// The status of the document switched response.
    pub status: DocumentSwitchedResponseStatus,
}

/// The document updated request.
#[derive(Clone, Debug, PartialEq)]
pub struct DocumentUpdatedRequest {
    /// The document ID.
    pub document_id: String,
    /// The serialized document.
    pub serialized_document: Vec<u8>,
}

/// The status of the document updated response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum DocumentUpdatedResponseStatus {
    /// The status is unknown.
    #[default]
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is processing error.
    StatusProcessingError = 2,
}

/// The document updated response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DocumentUpdatedResponse {
    /// The status of the document updated response.
    pub status: DocumentUpdatedResponseStatus,
}

/// Represents a color.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Default)]
pub struct Color {
    /// Red value.
    pub r: u32,
    /// Green value.
    pub g: u32,
    /// Blue value.
    pub b: u32,
    /// Alpha value.
    pub a: u32,
}

/// The design token update request.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignTokenUpdateRequest {
    /// The theme to use.
    pub theme: String,
    /// The variable mode to use.
    pub variable_mode: String,
    /// Color tokens map.
    pub color_tokens: std::collections::HashMap<String, Color>,
}

/// The design token update response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct DesignTokenUpdateResponse {}

/// The locale update request.
#[derive(Clone, Debug, PartialEq)]
pub struct LocaleUpdateRequest {
    /// The language tag to use.
    pub language_tag: String,
}

/// The locale update response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct LocaleUpdateResponse {}

/// The change variant request.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangeVariantRequest {
    /// The node ID.
    pub node_id: String,
    /// The variant spec.
    pub variant_spec: String,
    /// The animation name.
    pub animation_name: Option<String>,
}

/// The status of the change variant response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum ChangeVariantResponseStatus {
    /// The status is unknown.
    #[default]
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is invalid request.
    StatusInvalidRequest = 2,
}

/// The change variant response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChangeVariantResponse {
    /// The status of the change variant response.
    pub status: ChangeVariantResponseStatus,
}

/// The change container configuration request.
#[derive(Clone, Debug, PartialEq)]
pub struct ChangeContainerConfigurationRequest {
    /// The display ID.
    pub display_id: u32,
    /// The width of the container.
    pub width: u32,
    /// The height of the container.
    pub height: u32,
    /// The DPI of the container.
    pub dpi: u32,
}

/// The status of the change container configuration response.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord, Default)]
#[repr(i32)]
pub enum ChangeContainerConfigurationResponseStatus {
    /// The status is unknown.
    #[default]
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is invalid request.
    StatusInvalidRequest = 2,
}

/// The change container configuration response.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct ChangeContainerConfigurationResponse {
    /// The status of the change container configuration response.
    pub status: ChangeContainerConfigurationResponseStatus,
}
