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

use std::time::Duration;

use crate::latency_tokens::resolution_token::ResolveLatencyToken;
use crate::monitoring::HarryLooperPerformanceReport;
use crate::monitoring::RendererId;
use crate::monitoring::RendererPerformanceReport;
use crate::monitoring_error::MonitoringError;

/// Identifier for a renderer, for which metrics should be collected in isolation.
#[derive(Debug, Hash, PartialEq, Eq, Clone)]
pub enum Renderer {
    /// Renderer identified by Display ID
    DisplayId(u32),
    /// Renderer identified by External Context string
    ExternalContext(String),
}

impl Renderer {
    /// Converts the enum to its protobuf representation.
    pub fn to_proto(&self) -> RendererId {
        match &self {
            Self::DisplayId(id) => RendererId {
                id: Some(crate::monitoring::renderer_id::Id::DisplayId(*id)),
                ..Default::default()
            },
            Self::ExternalContext(context) => RendererId {
                id: Some(crate::monitoring::renderer_id::Id::ExternalContext(context.clone())),
                ..Default::default()
            },
        }
    }
}

/// Definition to monitor performance in the HAR Framework.
pub trait HarPerformanceMonitor: Send + Sync {
    /// Creates a new token to measure latency and rendering rate for given renderer.
    /// The token is created before a displaylist is created, and is expected to be resolved
    /// by the platform-specific looper when the frame has been rendered.
    fn rendering_token(&self, renderer: &Renderer) -> Result<ResolveLatencyToken, MonitoringError>;

    /// Returns renderer performance reports for a specific renderer
    fn renderer_performance(
        &self,
        renderer: &Renderer,
    ) -> Result<RendererPerformanceReport, MonitoringError>;

    /// Increments the counter for actions processed by the main Harry looper.
    fn increment_action_processed(&self) -> Result<(), MonitoringError>;

    /// Indicates that a new document has been loaded. Used to calculate first
    /// frame rendered times.
    fn document_swapped(&mut self, document_id: &str) -> Result<(), MonitoringError>;

    /// Returns the elapsed time since application start, according to the monitor's
    /// time provider.
    fn get_elapsed(&self) -> Duration;

    /// Returns a performance report for the Harry Looper.
    fn looper_performance(&self) -> Result<HarryLooperPerformanceReport, MonitoringError>;

    /// Blocks until the first frame for the given document id has been rendered.
    fn wait_for_first_frame(&self, document_id: &str) -> Result<(), MonitoringError>;
}
