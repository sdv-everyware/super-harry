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

//! Defines the Debug API for Harry, the reference implementation.
//! \
//! This module contains the data structures and traits that define the Debug API.

/// A request to move Buggy
pub struct MoveBuggyRequest {
    /// Target x coordinate
    pub x: f32,
    /// Target y coordinate
    pub y: f32,
    /// Target telltale name
    pub telltale_name: Option<String>,
}

/// The status of the debug response.
// From: debug.proto
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum DebugResponseStatus {
    /// The status is unknown.
    StatusUnknown = 0,
    /// The status is OK.
    StatusOk = 1,
    /// The status is not delivered.
    StatusNotDelivered = 2,
}

/// The debug response.
#[derive(Clone, Debug, PartialEq)]
pub struct DebugResponse {
    /// The status of the change container configuration response.
    pub status: DebugResponseStatus,
}

/// Debug message request enum
pub enum DebugRequest {
    /// Move Buggy enum value
    MoveBuggy(MoveBuggyRequest),
    /// Set debug outlines
    SetDebugOutlines(SetDebugOutlinesRequest),
}

/// A request to set debug outlines
#[derive(Clone, Debug, PartialEq)]
pub struct SetDebugOutlinesRequest {
    /// List of node debug statuses
    pub statuses: Vec<TelltaleDebugStatus>,
}

/// The debug status of a node
#[derive(Clone, Debug, PartialEq)]
pub struct TelltaleDebugStatus {
    /// The node ID
    pub node_id: String,
    /// The debug status
    pub status: DebugStatus,
}

/// The status of a node
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
#[repr(i32)]
pub enum DebugStatus {
    /// No outline
    Normal = 0,
    /// Green: Telltale is correctly visible
    Match = 1,
    /// Yellow: Telltale is visible but should be off
    FalsePositive = 2,
    /// Red: Telltale should be on but is not visible
    Missing = 3,
}
