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

//! gRPC server for vehicle data.

use crate::shared::TelltaleStatus;
use harry_app_core::data_channel::{DebugCallback, VehicleDataCallback};
use harry_control_api::server::DataService;
use harry_control_api::vehicle_data::{PublishVehicleDataRequest, Telltale};
use std::net::SocketAddr;
use std::sync::mpsc;
use tracing::instrument;

// Processes a PublishVehicleDataRequest and sends the data on a channel.
#[derive(Clone)]
pub struct VehicleDataHandler {
    tx: mpsc::Sender<TelltaleStatus>,
}

impl VehicleDataHandler {
    pub fn new(tx: mpsc::Sender<TelltaleStatus>) -> Self {
        Self { tx }
    }
}

impl VehicleDataCallback for VehicleDataHandler {
    #[instrument(skip(self, request))]
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        if let PublishVehicleDataRequest::TelltaleStatus(telltale_status) = request {
            let visibility = telltale_status.status.alert;
            let topic = telltale_status.topic;

            match topic {
                Telltale::Abs
                | Telltale::Airbag
                | Telltale::Brake
                | Telltale::FogLights
                | Telltale::Hibeam
                | Telltale::Lowbeam
                | Telltale::LowTirePressure
                | Telltale::ParkLights
                | Telltale::SeatbeltDriver
                | Telltale::SeatbeltPassenger
                | Telltale::Traction => {
                    if self.tx.send(TelltaleStatus { topic, visibility }).is_err() {
                        log::error!("Failed to send telltale status");
                    }
                }
                _ => {}
            }
        }
        Ok(())
    }
}

// These default impls are necessary to satisfy the DataCallback trait.
impl harry_control_api::DriverUiCallback for VehicleDataHandler {
    fn heartbeat(
        &self,
        _request: harry_control_api::driver_ui::HeartbeatRequest,
    ) -> Result<harry_control_api::driver_ui::HeartbeatResponse, String> {
        Ok(Default::default())
    }

    fn document_switched(
        &self,
        _request: harry_control_api::driver_ui::DocumentSwitchedRequest,
    ) -> Result<harry_control_api::driver_ui::DocumentSwitchedResponse, String> {
        Ok(Default::default())
    }

    fn document_updated(
        &self,
        _request: harry_control_api::driver_ui::DocumentUpdatedRequest,
    ) -> Result<harry_control_api::driver_ui::DocumentUpdatedResponse, String> {
        Ok(Default::default())
    }

    fn design_token_update(
        &self,
        _request: harry_control_api::driver_ui::DesignTokenUpdateRequest,
    ) -> Result<harry_control_api::driver_ui::DesignTokenUpdateResponse, String> {
        Ok(Default::default())
    }

    fn locale_update(
        &self,
        _request: harry_control_api::driver_ui::LocaleUpdateRequest,
    ) -> Result<harry_control_api::driver_ui::LocaleUpdateResponse, String> {
        Ok(Default::default())
    }

    fn change_variant(
        &self,
        _request: harry_control_api::driver_ui::ChangeVariantRequest,
    ) -> Result<harry_control_api::driver_ui::ChangeVariantResponse, String> {
        Ok(Default::default())
    }

    fn change_container_configuration(
        &self,
        _request: harry_control_api::driver_ui::ChangeContainerConfigurationRequest,
    ) -> Result<harry_control_api::driver_ui::ChangeContainerConfigurationResponse, String> {
        Ok(Default::default())
    }
}

impl DebugCallback for VehicleDataHandler {
    fn move_buggy(
        &self,
        _request: harry_control_api::debug::MoveBuggyRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        Ok(harry_control_api::debug::DebugResponse {
            status: harry_control_api::debug::DebugResponseStatus::StatusOk,
        })
    }

    fn set_debug_outlines(
        &self,
        _request: harry_control_api::debug::SetDebugOutlinesRequest,
    ) -> Result<harry_control_api::debug::DebugResponse, String> {
        Ok(harry_control_api::debug::DebugResponse {
            status: harry_control_api::debug::DebugResponseStatus::StatusOk,
        })
    }
}

pub struct VehicleDataServer {}

impl VehicleDataServer {
    pub fn new() -> Self {
        Self {}
    }

    #[instrument(skip(self, tx))]
    pub fn start(
        &self,
        listen_addresses: Vec<SocketAddr>,
        tx: mpsc::Sender<TelltaleStatus>,
    ) -> Result<Box<dyn harry_control_api::server::ServiceToken>, String> {
        log::info!("Safety Monitor GRPC Server starting for address(es): {listen_addresses:?}");

        #[cfg(not(target_os = "android"))]
        let grpc = harry_tonic_server::TonicVehicleDataServer::new(listen_addresses)
            .expect("Cannot create grpc server");

        #[cfg(target_os = "android")]
        let grpc = harry_grpcio_server::HarGrpcioServer::new(listen_addresses)
            .expect("Cannot create grpc server");

        let data_handler = VehicleDataHandler::new(tx);

        // Start the server.
        match grpc.start(data_handler) {
            Ok(mut service_token) => {
                match service_token.check_status() {
                    Ok(status) => {
                        let status: harry_control_api::server::ServiceStatus = status;
                        log::info!("Server status on start: {:?}", status);
                    }
                    Err(e) => {
                        log::error!("Failed to check server status on start: {}", e);
                    }
                }
                log::info!("gRPC server started.");
                Ok(service_token)
            }
            Err(e) => {
                log::error!("Failed to start gRPC server: {}", e);
                Err(e)
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry_control_api::vehicle_data::{PublishTelltaleStatus, TellTaleStatus, Telltale};

    #[test]
    fn test_publish_vehicle_data() {
        let (tx, rx) = mpsc::channel();
        let handler = VehicleDataHandler::new(tx);
        let request = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
            topic: Telltale::Abs,
            status: TellTaleStatus { alert: true },
        });
        handler.publish_vehicle_data(request).unwrap();
        let received = rx.recv().unwrap();
        assert_eq!(received, TelltaleStatus { topic: Telltale::Abs, visibility: true });
    }

    #[test]
    fn test_publish_vehicle_data_ignored() {
        let (tx, rx) = mpsc::channel();
        let handler = VehicleDataHandler::new(tx);
        let request = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
            topic: Telltale::OilPressure,
            status: TellTaleStatus { alert: true },
        });
        handler.publish_vehicle_data(request).unwrap();
        assert!(rx.try_recv().is_err());
    }
}
