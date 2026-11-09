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

//! This crate provides a tonic based grpc server for harry.
//!
//! The server is implemented using the `tonic` crate and provides a `VehicleDataService` that
//! can be used to handle vehicle data requests.

use crate::driver_ui_service::DriverUiServiceImpl;
use crate::legacy_vehicle_data_service::LegacyVehicleDataService;
use harry_control_api::driver_ui::MAX_DOCUMENT_SIZE;
use harry_control_api::server::{DataService, ServiceStatus, ServiceToken};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::com_sdv_google_display_safety_grpc::sdv_vehicle_data_grpc_server::SdvVehicleDataGrpcServer;
use harry_vehicle_data_grpc::driverui::driver_ui_service_server::DriverUiServiceServer;
use harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data_service_server::VehicleDataServiceServer;
use std::net::SocketAddr;
use std::sync::{Arc, Mutex};
use std::thread;
use std::thread::JoinHandle;
use tokio::runtime::Runtime;
use tonic::transport::Server;
use vehicle_data_service::VehicleDataService;

pub mod client;
mod driver_ui_service;
mod legacy_vehicle_data_service;
mod vehicle_data_service;

/// A [`DataService`] that uses tonic to provide a gRPC server for vehicle data.
///
/// This server is responsible for listening on a set of ports and serving the vehicle data
/// service.
pub struct TonicVehicleDataServer {
    listening_ports: Vec<SocketAddr>,
}

impl TonicVehicleDataServer {
    /// Creates a new `TonicVehicleDataService` that will listen on the given addresses.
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

    /// Creates the vehicle data service that will be served by the server.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    fn create_vehicle_data_service<DataCallbackType: DataCallback + Send + Sync + 'static>(
        callback: DataCallbackType,
    ) -> SdvVehicleDataGrpcServer<VehicleDataService<DataCallbackType>> {
        let service = VehicleDataService::new(Arc::new(Mutex::new(callback)));
        let server = SdvVehicleDataGrpcServer::new(service);
        server
    }

    /// Creates the legacy vehicle data service that will be served by the server.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    fn create_legacy_vehicle_data_service<
        DataCallbackType: DataCallback + Send + Sync + 'static,
    >(
        callback: DataCallbackType,
    ) -> VehicleDataServiceServer<LegacyVehicleDataService<DataCallbackType>> {
        let service = LegacyVehicleDataService::new(Arc::new(Mutex::new(callback)));
        let server = VehicleDataServiceServer::new(service);
        server
    }

    // Creates the driver UI service that will be served by the server.
    fn create_driver_ui_service<DataCallbackType: DataCallback + Send + Sync + 'static>(
        callback: DataCallbackType,
    ) -> DriverUiServiceServer<DriverUiServiceImpl<DataCallbackType>> {
        let service = DriverUiServiceImpl::new(Arc::new(Mutex::new(callback)));
        let server = DriverUiServiceServer::new(service)
            // Set the maximum size of a message the server can receive.
            .max_decoding_message_size(MAX_DOCUMENT_SIZE)
            // Set the maximum size of a message the server can send.
            .max_encoding_message_size(MAX_DOCUMENT_SIZE);
        server
    }
}

impl<DataCallbackType: DataCallback + Clone + Send + Sync + 'static> DataService<DataCallbackType>
    for TonicVehicleDataServer
{
    /// Starts the tonic gRPC server in a new thread. The returned `JoinHandle` can be used to
    /// wait for the server thread to finish.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    fn start(self, callback: DataCallbackType) -> Result<Box<dyn ServiceToken>, String> {
        let handle = thread::spawn(move || {
            let rt = Runtime::new().unwrap();
            rt.block_on(async {
                let vehicle_data_service = Self::create_vehicle_data_service(callback.clone());
                let legacy_vehicle_data_service =
                    Self::create_legacy_vehicle_data_service(callback.clone());
                let driver_ui_service = Self::create_driver_ui_service(callback);

                let servers = self.listening_ports.into_iter().map(move |addr| {
                    Server::builder()
                        .add_service(vehicle_data_service.clone())
                        .add_service(legacy_vehicle_data_service.clone())
                        .add_service(driver_ui_service.clone())
                        .serve(addr)
                });
                for result in futures::future::join_all(servers).await {
                    result.unwrap();
                }
            });
        });
        Ok(Box::new(JoinHandleToken::new(handle)))
    }
}

/// A [`ServiceToken`] that wraps a `JoinHandle`.
///
/// This token is used to check the status of the server thread. When this token is dropped,
/// the server thread will continue to run.
struct JoinHandleToken {
    handle: Option<JoinHandle<()>>,
    status: Option<Result<ServiceStatus, String>>,
}

impl JoinHandleToken {
    /// Creates a new `JoinHandleToken`.
    pub fn new(handle: JoinHandle<()>) -> Self {
        Self { handle: Some(handle), status: None }
    }
}

impl ServiceToken for JoinHandleToken {
    /// Checks the status of the server thread.
    ///
    /// This function will check if the server thread is still running. If the thread has
    /// finished, this function will return the status of the thread.
    fn check_status(&mut self) -> Result<ServiceStatus, String> {
        if let Some(join_handle) = self.handle.take() {
            // Non-blocking JoinHandle status check.
            if join_handle.is_finished() {
                let status = match join_handle.join() {
                    Ok(_) => Ok(ServiceStatus::Completed),
                    Err(err) => {
                        let err_string = format!("Service resulted in an error: {err:?}");
                        Err(err_string)
                    }
                };
                self.status.replace(status.clone());
                status
            } else {
                let _ = self.handle.replace(join_handle);
                Ok(ServiceStatus::Running)
            }
        } else {
            self.status.clone().unwrap_or_else(|| Err("Service has unknown status".to_string()))
        }
    }
}
