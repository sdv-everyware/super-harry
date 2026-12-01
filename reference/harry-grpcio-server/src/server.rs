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

//! A grpcio based server builder.
//!
//! This crate provides a `HarGrpcioServerBuilder` that can be used to create a gRPC server
//! that handles vehicle data. The server is built on top of the `grpcio` crate.

use crate::channel::build_channel;
use crate::debug_service::DebugGrpcioService;
use crate::driver_ui_service::DriverUiGrpcioService;
use grpcio::EnvBuilder;
use grpcio::ResourceQuota;
use grpcio::Server;
use grpcio::ServerBuilder;
use grpcio::ServerCredentials;
use grpcio::Service;
use harry_control_api::server::DataService;
use harry_control_api::server::ServiceStatus;
use harry_control_api::server::ServiceToken;
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::debug_grpc::create_debug_service;
use harry_vehicle_data_grpc::driverui_grpc::create_driver_ui_service;
use harry_vehicle_data_grpc::vehicledata_grpc_service_grpc::create_sdv_vehicle_data_grpc;
use std::net::SocketAddr;
use std::sync::Arc;
use vehicle_data_service::VehicleDataGrpcioService;

mod adas_mapper;
mod debug_service;
mod driver_ui_service;
mod vehicle_data_service;

/// A channel builder.
pub(crate) mod channel;

/// Builder for a gRPC server that handles vehicle data.
///
/// This builder is used to configure and create a gRPC server that listens on a set of ports
/// and serves the vehicle data service.
#[allow(dead_code)]
pub struct HarGrpcioServer {
    listening_ports: Vec<SocketAddr>,
}

#[allow(dead_code)]
impl HarGrpcioServer {
    /// Creates a new `HarGrpcioServerBuilder` instance.
    ///
    /// # Arguments
    ///
    /// * `listening_ports` - A vector of strings representing the addresses to listen on.
    pub fn new(listening_ports: Vec<SocketAddr>) -> Result<Self, String> {
        if listening_ports.is_empty() {
            return Err("No listening ports were set.".into());
        }
        Ok(Self { listening_ports })
    }

    /// Creates the gRPC services that will be served by the server.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    fn create_services<DataCallbackType: DataCallback + Send + Sync + Clone + 'static>(
        callback: DataCallbackType,
    ) -> Vec<Service> {
        vec![
            create_sdv_vehicle_data_grpc(VehicleDataGrpcioService::new(callback.clone())),
            create_driver_ui_service(DriverUiGrpcioService::new(callback.clone())),
            create_debug_service(DebugGrpcioService::new(callback)),
        ]
    }
}

impl<DataCallbackType: DataCallback + Send + Sync + Clone + 'static> DataService<DataCallbackType>
    for HarGrpcioServer
{
    /// Starts the grpcio gRPC server.
    ///
    /// This function creates and starts the gRPC server in the current thread. The returned
    /// `ServiceToken` can be used to check the status of the server.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    fn start(self, callback: DataCallbackType) -> Result<Box<dyn ServiceToken>, String> {
        let services = Self::create_services(callback);
        let env = Arc::new(EnvBuilder::new().build());

        // Create server
        let quota = ResourceQuota::new(Some("HarryGrpcServer")).resize_memory(100 * 1024 * 1024);
        let server_ch_builder = build_channel().set_resource_quota(quota);

        let Self { listening_ports } = self;

        let mut server = ServerBuilder::new(env.clone());
        for service in services {
            server = server.register_service(service);
        }
        let mut server = server
            .channel_args(server_ch_builder.build_args())
            .build()
            .map_err(|err| format!("Error starting GRPC server: {err:?}"))?;

        for addr in listening_ports {
            server
                .add_listening_port(addr.to_string(), ServerCredentials::insecure())
                .unwrap_or_else(|err| panic!("Error adding listening port. Err: {err:?}"));
        }
        server.start();
        Ok(Box::new(GrpcioServiceToken::new(server)))
    }
}

/// A token that represents a running grpcio server.
///
/// This token can be used to check the status of the server. When this token is dropped,
/// the server will be dropped.
struct GrpcioServiceToken {
    _server: Server,
}

impl GrpcioServiceToken {
    /// Creates a new `GrpcioServiceToken`.
    pub fn new(server: Server) -> Self {
        Self { _server: server }
    }
}

impl ServiceToken for GrpcioServiceToken {
    /// Checks the status of the server.
    fn check_status(&mut self) -> Result<ServiceStatus, String> {
        Ok(ServiceStatus::Running)
    }
}

/// Unmangled entry point for dynamic loading via libloading / dlopen.
#[no_mangle]
pub fn start_grpc_plugin_entry(
    listening_ports: Vec<SocketAddr>,
    callback: Arc<dyn DataCallback + Send + Sync>,
) -> Result<Box<dyn ServiceToken>, String> {
    log::info!("Dynamic gRPC Plugin: Initializing with {:?}...", listening_ports);
    let server = HarGrpcioServer::new(listening_ports)?;
    let token = server.start(callback)?;
    log::info!("Dynamic gRPC Plugin: Server started successfully.");
    Ok(token)
}
