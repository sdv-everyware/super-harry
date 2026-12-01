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

use grpcio::Channel;
use harry_control_api::debug as har;
use harry_vehicle_data_grpc::debug as grpc;
use harry_vehicle_data_grpc::debug_grpc::DebugServiceClient;

/// A gRPC client for the debug service.
pub struct DebugClient {
    grpc_client: DebugServiceClient,
}

impl DebugClient {
    /// Creates a new debug client with the given channel.
    pub fn with_channel(channel: Channel) -> Self {
        Self { grpc_client: DebugServiceClient::new(channel) }
    }

    /// Sends a move buggy request.
    pub fn move_buggy(&self, request: har::MoveBuggyRequest) -> Result<har::DebugResponse, String> {
        let mut grpc_req = grpc::MoveBuggyRequest::new();
        grpc_req.x = request.x;
        grpc_req.y = request.y;
        if let Some(name) = request.telltale_name {
            grpc_req.telltale_name = name;
        }

        let response = self.grpc_client.move_buggy(&grpc_req).map_err(|e| e.to_string())?;

        Ok(har::DebugResponse {
            status: match response.status.enum_value() {
                Ok(grpc::DebugResponseStatus::STATUS_UNKNOWN) => {
                    har::DebugResponseStatus::StatusUnknown
                }
                Ok(grpc::DebugResponseStatus::STATUS_OK) => har::DebugResponseStatus::StatusOk,
                Ok(grpc::DebugResponseStatus::STATUS_NOT_DELIVERED) => {
                    har::DebugResponseStatus::StatusNotDelivered
                }
                Ok(grpc::DebugResponseStatus::STATUS_SDV_ERROR)
                | Ok(grpc::DebugResponseStatus::STATUS_PROTOCOL_ERROR) => {
                    har::DebugResponseStatus::StatusNotDelivered
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }

    /// Sends a debug outline request.
    pub fn set_debug_outlines(
        &self,
        request: har::SetDebugOutlinesRequest,
    ) -> Result<har::DebugResponse, String> {
        let mut grpc_req = grpc::SetDebugOutlinesRequest::new();
        grpc_req.statuses = request
            .statuses
            .into_iter()
            .map(|s| {
                let mut status = grpc::TelltaleDebugStatus::new();
                status.node_id = s.node_id;
                status.status = match s.status {
                    har::DebugStatus::Normal => grpc::telltale_debug_status::Status::NORMAL,
                    har::DebugStatus::Match => grpc::telltale_debug_status::Status::MATCH,
                    har::DebugStatus::FalsePositive => {
                        grpc::telltale_debug_status::Status::FALSE_POSITIVE
                    }
                    har::DebugStatus::Missing => grpc::telltale_debug_status::Status::MISSING,
                }
                .into();
                status
            })
            .collect();

        let response = self.grpc_client.set_debug_outlines(&grpc_req).map_err(|e| e.to_string())?;

        Ok(har::DebugResponse {
            status: match response.status.enum_value() {
                Ok(grpc::DebugResponseStatus::STATUS_UNKNOWN) => {
                    har::DebugResponseStatus::StatusUnknown
                }
                Ok(grpc::DebugResponseStatus::STATUS_OK) => har::DebugResponseStatus::StatusOk,
                Ok(grpc::DebugResponseStatus::STATUS_NOT_DELIVERED) => {
                    har::DebugResponseStatus::StatusNotDelivered
                }
                Ok(grpc::DebugResponseStatus::STATUS_SDV_ERROR)
                | Ok(grpc::DebugResponseStatus::STATUS_PROTOCOL_ERROR) => {
                    har::DebugResponseStatus::StatusNotDelivered
                }
                Err(e) => {
                    return Err(format!("Unknown status: {e:?}"));
                }
            },
        })
    }
}
