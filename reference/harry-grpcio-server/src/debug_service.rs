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

// This module provides a gRPC service for HAR Debug messaging

use harry_control_api::debug as har;
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::debug as grpc;
use harry_vehicle_data_grpc::debug_grpc::DebugService;

#[derive(Clone)]
pub struct DebugGrpcioService<S: DataCallback> {
    service: S,
}

impl<S: DataCallback> DebugGrpcioService<S> {
    /// Creates a new `DebugGrpcioService`
    pub fn new(service: S) -> Self {
        Self { service }
    }
}

impl<S: DataCallback + Send + Sync + Clone + 'static> DebugService for DebugGrpcioService<S> {
    fn move_buggy(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::MoveBuggyRequest,
        sink: ::grpcio::UnarySink<grpc::DebugResponse>,
    ) {
        let har_request = har::MoveBuggyRequest {
            x: req.x,
            y: req.y,
            telltale_name: Some(req.telltale_name.clone()).filter(|s| !s.is_empty()),
        };

        match self.service.move_buggy(har_request) {
            Ok(response) => {
                let grpc_response = map_response(response);
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }

    fn set_debug_outlines(
        &mut self,
        _ctx: ::grpcio::RpcContext,
        req: grpc::SetDebugOutlinesRequest,
        sink: ::grpcio::UnarySink<grpc::DebugResponse>,
    ) {
        let har_request = har::SetDebugOutlinesRequest {
            statuses: req
                .statuses
                .into_iter()
                .map(|s| har::TelltaleDebugStatus {
                    node_id: s.node_id,
                    status: match s.status.enum_value() {
                        Ok(grpc::telltale_debug_status::Status::NORMAL) => har::DebugStatus::Normal,
                        Ok(grpc::telltale_debug_status::Status::MATCH) => har::DebugStatus::Match,
                        Ok(grpc::telltale_debug_status::Status::FALSE_POSITIVE) => {
                            har::DebugStatus::FalsePositive
                        }
                        Ok(grpc::telltale_debug_status::Status::MISSING) => {
                            har::DebugStatus::Missing
                        }
                        Err(_) => har::DebugStatus::Normal,
                    },
                })
                .collect(),
        };

        match self.service.set_debug_outlines(har_request) {
            Ok(response) => {
                let grpc_response = map_response(response);
                sink.success(grpc_response);
            }
            Err(err) => {
                sink.fail(grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    err,
                ));
            }
        }
    }
}

fn map_response(response: har::DebugResponse) -> grpc::DebugResponse {
    let mut grpc_response = grpc::DebugResponse::new();

    grpc_response.status = match response.status {
        har::DebugResponseStatus::StatusUnknown => grpc::DebugResponseStatus::STATUS_UNKNOWN,
        har::DebugResponseStatus::StatusOk => grpc::DebugResponseStatus::STATUS_OK,
        har::DebugResponseStatus::StatusNotDelivered => {
            grpc::DebugResponseStatus::STATUS_NOT_DELIVERED
        }
    }
    .into();
    grpc_response
}
