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

//! HAR-SDV-service connects to SDV Comms, Data tunnel and delivers events to HAR.

use crate::camera_grpc_proxy::CameraServiceGrpcProxy;
use crate::common::CAMERA_RPC_CLIENT_ADDRESS;
use crate::common::CAMERA_RPC_SERVER_HOST;
use crate::common::CAMERA_RPC_SERVER_PORT;
use crate::common::DRIVERUI_RPC_SERVER_HOST;
use crate::common::DRIVERUI_RPC_SERVER_PORT;
use crate::common::HAR_DRIVERUI_RPC_CLIENT_ADDRESS;
use crate::common::HAR_VEHICLE_DATA_GRPC;
use crate::common::PRODUCT_HAR_SAFETY_MONITOR_IP;
use crate::common::QNX_VEHICLE_DATA_PORT;
use crate::driverui_grpc_proxy::DriverUiGrpcProxy;
use crate::driverui_grpc_proxy::DriverUiSdvRpcProxy;
use crate::integrations_v1::create_topic_map;
use crate::mapper::HashMapTopicMapper;
use crate::mapper::SdvToHarMapper;
use crate::observe::start_monitoring_all_data;
use async_trait::async_trait;
use bundle::HarSdvServiceBundle as SdvVehicleDataClient;
use futures::SinkExt;
use grpcio::ChannelBuilder;
use grpcio::EnvBuilder;
use grpcio::WriteFlags;
use har_grpc_services::vehicledata_grpc::VehicleDataServiceClient;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundle;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundleLauncher;
use har_tracing_common::har_tracing::HarTracing;
use log::info;
use log::trace;
use log::warn;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear;
use rustutils::android::system_properties;
use sdv::mw::Communicate;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use sdv_mw_rs_com_sdv_google_display_safety_har_sdv_service_bundle as bundle;
use std::fmt::Debug;
use std::sync::Arc;
use tokio::sync::mpsc;
use tokio::time::sleep;
use tokio::time::timeout;
use tokio::time::Duration;
use tokio_util::sync::CancellationToken;
use tracing::instrument;

mod camera_grpc_proxy;
mod common;
mod driverui_grpc_proxy;
mod integrations_v1;
mod mapper;
mod observe;

/// Service bundle struct definition.
pub struct HarSdvServiceBundle {
    comms: Arc<dyn Communicate>,
    driverui_rpc_proxy: DriverUiGrpcProxy,
    camera_rpc_proxy: CameraServiceGrpcProxy,
    sm_address: Option<String>,
}

/// A message enum sent to Harry's Vehicle data server
#[derive(Debug, Clone)]
pub enum HarMessage {
    /// Tell Tale Status
    TellTaleStatus(String, bool),
    /// VehicleS peed
    VehicleSpeed(String, i32, f32),
    /// Tire Pressure
    TirePressure(String, u32),
    /// Current Gear
    CurrentGear(String, Gear),
    /// Engine RPM
    EngineRpm(String, u32),
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(AsyncServiceBundle<HarSdvServiceBundle>);

impl HarTracing for HarSdvServiceBundle {}

#[async_trait]
impl AsyncServiceBundleLauncher for HarSdvServiceBundle {
    fn new(comms: Arc<dyn Communicate>) -> Self {
        let sm_address = match system_properties::read(PRODUCT_HAR_SAFETY_MONITOR_IP) {
            Ok(Some(ip)) => Some(format!("{ip}:{QNX_VEHICLE_DATA_PORT}")),
            Ok(None) => {
                info!(
                    "Safety Monitor IP is not set by '{PRODUCT_HAR_SAFETY_MONITOR_IP:?}'. Safety Monitor Proxy not started."
                );
                // Safety Monitor Proxy won't be started.
                None
            }
            Err(e) => {
                info!(
                    "Could not fetch Safety Monitor IP property '{PRODUCT_HAR_SAFETY_MONITOR_IP:?}'.
                    Err: {e:?}. Safety Monitor Proxy not started."
                );
                // Safety Monitor Proxy won't be started.
                None
            }
        };
        let driverui_rpc_proxy = DriverUiGrpcProxy::new(format!(
            "{DRIVERUI_RPC_SERVER_HOST}:{DRIVERUI_RPC_SERVER_PORT}"
        ));
        let camera_rpc_proxy = CameraServiceGrpcProxy::new(format!(
            "{CAMERA_RPC_SERVER_HOST}:{CAMERA_RPC_SERVER_PORT}"
        ));
        HarSdvServiceBundle { comms, driverui_rpc_proxy, camera_rpc_proxy, sm_address }
    }
    async fn launch(self, cancellation_token: CancellationToken) -> Result<(), SdvStatus> {
        let _ = self.init_har_tracing();
        sdv_log::init_logger("har_sdv_svc_v1")
            .unwrap_or_else(|err| warn!("Error during logger initialization: {err:?}"));

        info!("Launching.");

        let ch_to_har_camera = ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
            .initial_reconnect_backoff(Duration::from_millis(10))
            .max_reconnect_backoff(Duration::from_millis(50))
            .connect(CAMERA_RPC_CLIENT_ADDRESS);

        let ch_to_har_driverui = ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
            .initial_reconnect_backoff(Duration::from_millis(10))
            .max_reconnect_backoff(Duration::from_millis(50))
            .connect(HAR_DRIVERUI_RPC_CLIENT_ADDRESS);

        // DriverUiSdvRpcProxy implements the SDV RPC server trait.
        let driverui_sdv_rpc: Arc<
            dyn com_sdv_google_display_safety_driver_ui_service_rpc::Interface,
        > = Arc::new(DriverUiSdvRpcProxy::new(ch_to_har_driverui.clone()));

        let _subscriber_service = SdvVehicleDataClient::builder()
            .set_comms(self.comms.clone())
            .set_server_driver_ui_service(driverui_sdv_rpc)
            .build()
            .await
            .unwrap_or_else(|e| panic!("{e}"));

        let (har_tx, har_rx) = mpsc::channel(32);
        let sm_address = self.sm_address.clone();
        // Maps from SDV-relevant Strings to sendable HAR vehicle data messages.
        let mapper = Arc::new(SdvToHarMapper::new(create_topic_map()));

        let vehicle_data_cancellation_token = cancellation_token.clone();
        let _sdv_vehicle_data_to_har_task = tokio::spawn(async move {
            let mut har_rx_pin = Box::pin(har_rx);
            loop {
                // Create client to transfer vehicle data
                let ch_to_har_vehicle_data =
                    ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
                        .initial_reconnect_backoff(Duration::from_millis(10))
                        .max_reconnect_backoff(Duration::from_millis(50))
                        .connect(HAR_VEHICLE_DATA_GRPC);
                let har_vehicle_data_client = VehicleDataServiceClient::new(ch_to_har_vehicle_data);
                let mut har_vehicle_data_clients = vec![har_vehicle_data_client];
                // Initialize the optional Safety Monitor Vehicle Data proxy.
                if let Some(sm_address) = sm_address.as_ref() {
                    let ch = ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
                        .initial_reconnect_backoff(Duration::from_millis(10))
                        .max_reconnect_backoff(Duration::from_millis(50))
                        .connect(sm_address);

                    let vehicle_data_client = VehicleDataServiceClient::new(ch);
                    har_vehicle_data_clients.push(vehicle_data_client);
                }

                let result = transfer_vehicle_data(
                    har_vehicle_data_clients,
                    &mut har_rx_pin,
                    vehicle_data_cancellation_token.clone(),
                    mapper.clone(),
                )
                .await;
                sleep(Duration::from_millis(100)).await;
                warn!("Reconnecting to HAR after receiving: {result:?}.");
            }
        });

        // The timeout for each bunch of observed units.
        let lookup_timeout = Duration::from_secs(20);
        let mut subscriptions = timeout(
            lookup_timeout,
            start_monitoring_all_data(self.comms.clone(), har_tx, cancellation_token.clone()),
        )
        .await
        .map_err(|err| {
            info!("Starting to monitor variants failed. {err:?}");
            Err(sdv::status::SdvStatus::new(sdv::status::SdvStatusCode::Cancelled))
        })??;
        info!("Monitoring vehicle data started");
        // Start other RPC services
        let mut driverui_rpc_proxy_token =
            self.driverui_rpc_proxy.run(Arc::new(EnvBuilder::new().build()), ch_to_har_driverui);
        let camera_rpc_proxy_token =
            self.camera_rpc_proxy.run(Arc::new(EnvBuilder::new().build()), ch_to_har_camera).ok();
        info!("HAR-SDV Service started.");
        while let Some(res) = subscriptions.join_next().await {
            if let Err(err) = res {
                // One of the futures has completed with an error which indicates an abnormal
                // behavior.
                // Initiating a resubscription could be performed at such a case.
                panic!("{err:?}");
            } else {
                info!("Task completed: {res:?}");
            }
        }
        info!("All observers completed.");
        driverui_rpc_proxy_token.shutdown();
        if let Some(mut camera_rpc_proxy_token) = camera_rpc_proxy_token {
            camera_rpc_proxy_token.shutdown();
        }
        info!("RPC Services stopped.");
        Ok(())
    }
}

#[instrument(skip_all)]
async fn transfer_vehicle_data(
    vehicle_data_clients: Vec<VehicleDataServiceClient>,
    har_rx: &mut mpsc::Receiver<HarMessage>,
    cancellation_token: CancellationToken,
    mapper: Arc<SdvToHarMapper<HashMapTopicMapper>>,
) -> Result<(), SdvStatus> {
    let mut clients = Vec::new();
    // Create the non-async GRPC clients.
    for vehicle_data_client in vehicle_data_clients.into_iter() {
        let client_setup_result = tokio::task::spawn_blocking(move || {
            // This closure now returns a Result to propagate gRPC errors
            vehicle_data_client.receive_vehicle_data().map(|(tx, rx)| (tx, rx, vehicle_data_client))
        })
        .await;

        match client_setup_result {
            Ok(Ok(client_tuple)) => {
                // spawn_blocking succeeded, and receive_vehicle_data succeeded
                info!("Created GRPC channel to HAR");
                clients.push(client_tuple);
            }
            Ok(Err(grpc_err)) => {
                // spawn_blocking succeeded, but receive_vehicle_data failed
                warn!("Failed to call Vehicle data api. Err: {grpc_err:?}");
                return Err(SdvStatus::with_message(
                    SdvStatusCode::Internal,
                    format!("Failed to establish GRPC stream with HAR: {grpc_err:?}"),
                ));
            }
            Err(join_err) => {
                // spawn_blocking task itself failed (e.g., panicked)
                warn!("Task for setting up GRPC to HAR failed: {join_err:?}");
                return Err(SdvStatus::with_message(
                    SdvStatusCode::Internal,
                    format!("Task for GRPC setup failed: {join_err:?}"),
                ));
            }
        }
    }

    info!("Waiting for messages to send to HAR");
    loop {
        tokio::select! {
            message = har_rx.recv() => {
                if let Some(message) = message {
                    let vehicle_data_message = convert_har_message_to_proto(&message, &mapper);
                    trace!("Sending: {vehicle_data_message:?}");
                    for client in &mut clients {
                        let (ref mut sender, _receiver, _vehicle_data_client) = client;
                        if let Err(err) =
                            sender.send((vehicle_data_message.clone(), WriteFlags::default())).await
                        {
                            warn!("Error sending message to HAR: {err:?}");
                            return Err(SdvStatus::with_message(
                                SdvStatusCode::Internal,
                                format!("Error sending message to HAR: {err:?}"),
                            ));
                        }
                    }
                } else {
                    warn!("GRPC Message channel closed.");
                    return Ok(());
                }
            },
            () = cancellation_token.cancelled() => {
                info!("GRPC to HAR canceled.");
                return Ok(());
            },
        };
    }
    // Clients and other references are dropped here, when returning.
}

/// Converts internal `HarMessage` to the gRPC `VehicleData` message using the provided mapper.
fn convert_har_message_to_proto(
    message: &HarMessage,
    mapper: &SdvToHarMapper<HashMapTopicMapper>,
) -> har_grpc_services::vehicledata::VehicleData {
    match message {
        HarMessage::TellTaleStatus(key, value) => mapper.map_bool(key.clone(), *value),
        HarMessage::VehicleSpeed(key, _value, value_f32) => mapper.map_f32(key.clone(), *value_f32),
        HarMessage::TirePressure(key, value) => mapper.map_u32(key.clone(), *value),
        HarMessage::CurrentGear(key, value) => mapper.map_string(
            key.clone(),
            match value {
                Gear::P => "P",
                Gear::R => "R",
                Gear::N => "N",
                Gear::D => "D",
            }
            .to_string(),
        ),
        HarMessage::EngineRpm(key, value) => mapper.map_u32(key.clone(), *value),
    }
}

#[cfg(test)]
#[test]
fn sanity_check_root() {
    assert_eq!(1, 1);
}

#[cfg(test)]
pub mod tests {
    use super::*;
    use crate::integrations_v1::create_topic_map;
    use crate::mapper::SdvToHarMapper;

    #[test]
    fn test_convert_har_message_to_proto_telltale() {
        let mapper = SdvToHarMapper::new(create_topic_map());
        let msg = HarMessage::TellTaleStatus("TellTaleStatus.PARK_LIGHTS".to_string(), true);
        let proto = convert_har_message_to_proto(&msg, &mapper);
        assert_eq!(proto.name, "park_lights");
        if let Some(har_grpc_services::vehicledata::vehicle_data::Data::DataBool(d)) = proto.data {
            assert!(d.dataBool);
        } else {
            panic!("Expected DataBool, found {:?}", proto.data);
        }
    }

    #[test]
    fn test_convert_har_message_to_proto_speed() {
        let mapper = SdvToHarMapper::new(create_topic_map());
        let msg = HarMessage::VehicleSpeed("VehicleSpeed.VEHICLE_SPEED".to_string(), 100, 100.5);
        let proto = convert_har_message_to_proto(&msg, &mapper);
        assert_eq!(proto.name, "vehicle_speed");
        if let Some(har_grpc_services::vehicledata::vehicle_data::Data::DataF32(d)) = proto.data {
            assert_eq!(d.dataF32, 100.5);
        } else {
            panic!("Expected DataF32, found {:?}", proto.data);
        }
    }

    #[test]
    fn test_convert_har_message_to_proto_tire_pressure() {
        let mapper = SdvToHarMapper::new(create_topic_map());
        let msg = HarMessage::TirePressure("TirePressure.REAR_LEFT".to_string(), 32);
        let proto = convert_har_message_to_proto(&msg, &mapper);
        assert_eq!(proto.name, "tire_pressure_rear_left");
        if let Some(har_grpc_services::vehicledata::vehicle_data::Data::DataU32(d)) = proto.data {
            assert_eq!(d.dataU32, 32);
        } else {
            panic!("Expected DataU32, found {:?}", proto.data);
        }
    }

    #[test]
    fn test_convert_har_message_to_proto_gear() {
        let mapper = SdvToHarMapper::new(create_topic_map());
        let msg = HarMessage::CurrentGear("CurrentGear.CURRENT_GEAR".to_string(), Gear::D);
        let proto = convert_har_message_to_proto(&msg, &mapper);
        assert_eq!(proto.name, "vehicle_gear");
        if let Some(har_grpc_services::vehicledata::vehicle_data::Data::DataString(d)) = proto.data
        {
            assert_eq!(d.dataString, "D");
        } else {
            panic!("Expected DataString, found {:?}", proto.data);
        }
    }
}
