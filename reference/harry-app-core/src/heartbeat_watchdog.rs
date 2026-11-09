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

//! A decorator for a `DriverUiCallback` that monitors heartbeats and detects timeouts.

use crate::data_channel::ChannelAdapter;
use harry_control_api::driver_ui::{
    ChangeContainerConfigurationRequest, ChangeContainerConfigurationResponse,
    ChangeVariantRequest, ChangeVariantResponse, DesignTokenUpdateRequest,
    DesignTokenUpdateResponse, DocumentSwitchedRequest, DocumentSwitchedResponse,
    DocumentUpdatedRequest, DocumentUpdatedResponse, HeartbeatRequest, HeartbeatResponse,
    HeartbeatSource, LocaleUpdateRequest, LocaleUpdateResponse,
};
use harry_control_api::vehicle_data::PublishVehicleDataRequest;
use harry_control_api::{DebugCallback, DriverUiCallback, VehicleDataCallback};
use std::collections::HashMap;
use std::sync::mpsc::{channel, RecvTimeoutError, Sender};
use std::thread;
use std::time::{Duration, Instant};

const TIMEOUT_MS: u64 = 2000;

/// A decorator that wraps a `DriverUiCallback` and `VehicleDataCallback` to monitor heartbeats
/// from different sources.
///
/// `HeartbeatWatchdog` starts a single worker thread to monitor heartbeats for all sources.
/// If a source fails to send a heartbeat within the `TIMEOUT_MS` duration, it's considered
/// disconnected.
#[derive(Clone)]
pub struct HeartbeatWatchdog {
    delegate: ChannelAdapter,
    sender: Sender<HeartbeatSource>,
}

impl HeartbeatWatchdog {
    /// Creates a new `HeartbeatWatchdog`.
    ///
    /// It takes a `ChannelAdapter` which it will delegate calls to. A single worker thread is
    /// spawned to monitor all heartbeat sources.
    ///
    /// The `initial_timeouts` parameter allows pre-registering sources with their last-seen times,
    /// making the watchdog immediately aware of them. This is useful for carrying over state
    /// across re-creations of the watchdog.
    pub fn new(delegate: ChannelAdapter) -> Self {
        let (tx, rx) = channel();

        let delegate_clone = delegate.clone();
        thread::spawn(move || {
            let mut last_seen: HashMap<HeartbeatSource, Instant> = HashMap::new();
            let timeout_duration = Duration::from_millis(TIMEOUT_MS);

            loop {
                // Calculate the duration until the next timeout.
                let loop_timeout =
                    last_seen.values().map(|timestamp| *timestamp + timeout_duration).min().map(
                        |next_deadline| next_deadline.saturating_duration_since(Instant::now()),
                    );

                // If loop_timeout is None, last_seen is empty; block until a heartbeat arrives.
                // Otherwise, wait for the calculated duration.
                let recv_result = match loop_timeout {
                    Some(timeout) => rx.recv_timeout(timeout),
                    None => rx.recv().map_err(|_| RecvTimeoutError::Disconnected),
                };

                match recv_result {
                    Ok(source) => {
                        last_seen.insert(source, Instant::now());
                    }
                    Err(RecvTimeoutError::Timeout) => {
                        // A calculated timeout occurred. The retain logic below will handle it.
                    }
                    Err(RecvTimeoutError::Disconnected) => {
                        // Watchdog was dropped, exit thread.
                        break;
                    }
                }

                last_seen.retain(|source, timestamp| {
                    if timestamp.elapsed() > timeout_duration {
                        if let Err(err) = delegate_clone.send_guest_disconnected(*source) {
                            log::warn!(
                                "Error delivering heart beat timeout for {:?}: {:?}",
                                source,
                                err
                            );
                        }
                        false // Remove
                    } else {
                        true // Keep
                    }
                });
            }
        });

        Self { delegate, sender: tx }
    }
}

impl VehicleDataCallback for HeartbeatWatchdog {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        self.delegate.publish_vehicle_data(request)
    }
}

impl DriverUiCallback for HeartbeatWatchdog {
    /// Processes a heartbeat request.
    ///
    /// It sends the heartbeat source to the worker thread to reset the timeout for that source.
    /// Finally, it delegates the request to the inner `ChannelAdapter`.
    fn heartbeat(&self, request: HeartbeatRequest) -> Result<HeartbeatResponse, String> {
        if self.sender.send(request.source).is_err() {
            log::error!("Heartbeat watchdog worker thread has terminated.");
        }
        self.delegate.heartbeat(request)
    }

    fn document_switched(
        &self,
        request: DocumentSwitchedRequest,
    ) -> Result<DocumentSwitchedResponse, String> {
        self.delegate.document_switched(request)
    }

    fn document_updated(
        &self,
        request: DocumentUpdatedRequest,
    ) -> Result<DocumentUpdatedResponse, String> {
        self.delegate.document_updated(request)
    }

    fn design_token_update(
        &self,
        request: DesignTokenUpdateRequest,
    ) -> Result<DesignTokenUpdateResponse, String> {
        self.delegate.design_token_update(request)
    }

    fn locale_update(&self, request: LocaleUpdateRequest) -> Result<LocaleUpdateResponse, String> {
        self.delegate.locale_update(request)
    }

    fn change_variant(
        &self,
        request: ChangeVariantRequest,
    ) -> Result<ChangeVariantResponse, String> {
        self.delegate.change_variant(request)
    }

    fn change_container_configuration(
        &self,
        request: ChangeContainerConfigurationRequest,
    ) -> Result<ChangeContainerConfigurationResponse, String> {
        self.delegate.change_container_configuration(request)
    }
}

impl DebugCallback for HeartbeatWatchdog {
    fn move_buggy(
        &self,
        request: harry_control_api::debug::MoveBuggyRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        self.delegate.move_buggy(request)
    }

    fn set_debug_outlines(
        &self,
        request: harry_control_api::debug::SetDebugOutlinesRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        self.delegate.set_debug_outlines(request)
    }
}
