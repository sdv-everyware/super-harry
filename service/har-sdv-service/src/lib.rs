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
use crate::common::INITIAL_RECONNECT_BACKOFF_MS;
use crate::common::MAX_RECONNECT_BACKOFF_MS;
use crate::common::PRODUCT_HAR_SAFETY_MONITOR_IP;
use crate::common::QNX_VEHICLE_DATA_PORT;
use crate::common::RECONNECT_RETRY_INTERVAL_MS;
use crate::driverui_grpc_proxy::DriverUiGrpcProxy;
use crate::driverui_grpc_proxy::DriverUiSdvRpcProxy;
use crate::observe::start_monitoring_all_data;
use async_trait::async_trait;
use bundle::HarSdvServiceBundle as SdvVehicleDataClient;
use grpcio::ChannelBuilder;
use grpcio::EnvBuilder;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundle;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundleLauncher;
use har_tracing_common::har_tracing::HarTracing;
use harry_control_api::vehicle_data as control_types;
use harry_control_api::VehicleDataCallback;
use harry_grpcio_client::vehicle_data_client::VehicleDataGrpcioClient;
use log::info;
use log::trace;
use log::warn;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear;
use rustutils::android::system_properties;
use sdv::mw::Communicate;
use sdv::status::SdvStatus;
use sdv::status::SdvStatusCode;
use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_service_bundle as bundle;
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
    /// Vehicle Speed
    VehicleSpeed(String, i32, f32),
    /// Tire Pressure
    TirePressure(String, u32),
    /// Current Gear
    CurrentGear(String, Gear),
    /// Engine RPM
    EngineRpm(String, u32),
    /// Range Remaining
    RangeRemaining(String, f32),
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
                None
            }
            Err(e) => {
                info!(
                    "Could not fetch Safety Monitor IP property '{PRODUCT_HAR_SAFETY_MONITOR_IP:?}'.
                    Err: {e:?}. Safety Monitor Proxy not started."
                );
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
            .initial_reconnect_backoff(Duration::from_millis(INITIAL_RECONNECT_BACKOFF_MS))
            .max_reconnect_backoff(Duration::from_millis(MAX_RECONNECT_BACKOFF_MS))
            .connect(CAMERA_RPC_CLIENT_ADDRESS);

        let ch_to_har_driverui = ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
            .initial_reconnect_backoff(Duration::from_millis(INITIAL_RECONNECT_BACKOFF_MS))
            .max_reconnect_backoff(Duration::from_millis(MAX_RECONNECT_BACKOFF_MS))
            .connect(HAR_DRIVERUI_RPC_CLIENT_ADDRESS);

        let driverui_sdv_rpc: Arc<
            dyn com_google_sdv_display_safety_driver_ui_service_rpc::Interface,
        > = Arc::new(DriverUiSdvRpcProxy::new(ch_to_har_driverui.clone()));

        let _subscriber_service = SdvVehicleDataClient::builder()
            .set_comms(self.comms.clone())
            .set_server_driver_ui_service(driverui_sdv_rpc)
            .build()
            .await
            .unwrap_or_else(|e| panic!("{e}"));

        let (har_tx, har_rx) = mpsc::channel(32);
        let sm_address = self.sm_address.clone();

        let vehicle_data_cancellation_token = cancellation_token.clone();
        let _sdv_vehicle_data_to_har_task = tokio::spawn(async move {
            let mut har_rx_pin = Box::pin(har_rx);
            loop {
                let ch_to_har_vehicle_data =
                    ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
                        .initial_reconnect_backoff(Duration::from_millis(
                            INITIAL_RECONNECT_BACKOFF_MS,
                        ))
                        .max_reconnect_backoff(Duration::from_millis(MAX_RECONNECT_BACKOFF_MS))
                        .connect(HAR_VEHICLE_DATA_GRPC);
                let har_vehicle_data_client =
                    VehicleDataGrpcioClient::with_channel(ch_to_har_vehicle_data);
                let mut clients = vec![NamedClient {
                    name: "Harry",
                    address: HAR_VEHICLE_DATA_GRPC.to_string(),
                    client: Arc::new(har_vehicle_data_client),
                }];
                if let Some(sm_address) = sm_address.as_ref() {
                    let ch = ChannelBuilder::new(Arc::new(EnvBuilder::new().build()))
                        .initial_reconnect_backoff(Duration::from_millis(
                            INITIAL_RECONNECT_BACKOFF_MS,
                        ))
                        .max_reconnect_backoff(Duration::from_millis(MAX_RECONNECT_BACKOFF_MS))
                        .connect(sm_address);

                    let vehicle_data_client = VehicleDataGrpcioClient::with_channel(ch);
                    clients.push(NamedClient {
                        name: "SafetyMonitor",
                        address: sm_address.clone(),
                        client: Arc::new(vehicle_data_client),
                    });
                }

                let result = transfer_vehicle_data(
                    clients,
                    &mut har_rx_pin,
                    vehicle_data_cancellation_token.clone(),
                )
                .await;
                sleep(Duration::from_millis(RECONNECT_RETRY_INTERVAL_MS)).await;
                warn!("Reconnecting to HAR after receiving: {result:?}.");
            }
        });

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
        let mut driverui_rpc_proxy_token =
            self.driverui_rpc_proxy.run(Arc::new(EnvBuilder::new().build()), ch_to_har_driverui);
        let camera_rpc_proxy_token =
            self.camera_rpc_proxy.run(Arc::new(EnvBuilder::new().build()), ch_to_har_camera).ok();
        info!("HAR-SDV Service started.");
        info!("HAR Ready");
        while let Some(res) = subscriptions.join_next().await {
            if let Err(err) = res {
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

struct NamedClient {
    name: &'static str,
    address: String,
    client: Arc<VehicleDataGrpcioClient>,
}

#[instrument(skip_all)]
async fn transfer_vehicle_data(
    clients: Vec<NamedClient>,
    har_rx: &mut mpsc::Receiver<HarMessage>,
    cancellation_token: CancellationToken,
) -> Result<(), SdvStatus> {
    if clients.is_empty() {
        return Err(SdvStatus::with_message(
            SdvStatusCode::Internal,
            "No clients available to send vehicle data".to_string(),
        ));
    }

    info!("Starting vehicle data transfer to {} endpoint(s)", clients.len());
    for target in &clients {
        info!("  -> Registered vehicle data endpoint [{}]: {}", target.name, target.address);
    }

    info!("Waiting for messages to send to HAR");
    loop {
        tokio::select! {
            message = har_rx.recv() => {
                if let Some(message) = message {
                    if let Some(request) = convert_har_message_to_request(&message) {
                        trace!("Sending: {request:?}");
                        for target in &clients {
                            let client = target.client.clone();
                            let request_clone = request.clone();
                            let target_name = target.name;
                            let target_addr = target.address.clone();
                            let send_result = tokio::task::spawn_blocking(move || {
                                client.publish_vehicle_data(request_clone)
                            }).await;

                            match send_result {
                                Ok(Ok(_)) => {
                                    trace!(
                                        "Successfully sent vehicle data to [{target_name}] \
                                         ({target_addr})"
                                    );
                                }
                                Ok(Err(err)) => {
                                    warn!(
                                        "Failed to send vehicle data to [{target_name}] \
                                         ({target_addr}): {err:?}. Underlying gRPC channel will \
                                         auto-retry."
                                    );
                                }
                                Err(join_err) => {
                                    warn!(
                                        "Task sending vehicle data to [{target_name}] \
                                         ({target_addr}) panicked: {join_err:?}"
                                    );
                                }
                            }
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
}

/// Converts internal `HarMessage` to the gRPC `PublishVehicleDataRequest`.
fn convert_har_message_to_request(
    message: &HarMessage,
) -> Option<control_types::PublishVehicleDataRequest> {
    match message {
        HarMessage::TellTaleStatus(key, value) => {
            let topic = match key.as_str() {
                "TellTaleStatus.OIL_PRESSURE" => control_types::Telltale::OilPressure,
                "TellTaleStatus.ENGINE_TEMP" => control_types::Telltale::EngineTemp,
                "TellTaleStatus.CHECK_ENGINE" => control_types::Telltale::CheckEngine,
                "TellTaleStatus.CHARGING_FAILURE" => control_types::Telltale::ChargingFailure,
                "TellTaleStatus.SEATBELT_DRIVER" => control_types::Telltale::SeatbeltDriver,
                "TellTaleStatus.SEATBELT_PASSENGER" => control_types::Telltale::SeatbeltPassenger,
                "TellTaleStatus.LOW_TIRE_PRESSURE" => control_types::Telltale::LowTirePressure,
                "TellTaleStatus.AIRBAG" => control_types::Telltale::Airbag,
                "TellTaleStatus.ABS" => control_types::Telltale::Abs,
                "TellTaleStatus.BRAKE" => control_types::Telltale::Brake,
                "TellTaleStatus.TRACTION" => control_types::Telltale::Traction,
                "TellTaleStatus.FOG_LIGHTS" => control_types::Telltale::FogLights,
                "TellTaleStatus.PARK_LIGHTS" => control_types::Telltale::ParkLights,
                "TellTaleStatus.HIBEAM" => control_types::Telltale::Hibeam,
                "TellTaleStatus.LOWBEAM" => control_types::Telltale::Lowbeam,
                "TellTaleStatus.TURN_SIGNAL_LEFT" => control_types::Telltale::TurnSignalLeft,
                "TellTaleStatus.TURN_SIGNAL_RIGHT" => control_types::Telltale::TurnSignalRight,
                "TellTaleStatus.ADAS" => control_types::Telltale::Adas,
                "TellTaleStatus.MAX_SPEED_DISPLAYED" => control_types::Telltale::MaxSpeedDisplayed,
                "TellTaleStatus.SPEED_LIMIT_DISPLAYED" => {
                    control_types::Telltale::SpeedLimitDisplayed
                }
                "TellTaleStatus.EMERGENCY_LIGHT" => control_types::Telltale::EmergencyLight,
                "TellTaleStatus.OPEN_DOORS" => control_types::Telltale::OpenDoors,
                "TellTaleStatus.OPEN_TRUNK" => control_types::Telltale::OpenTrunk,
                _ => return None,
            };
            Some(control_types::PublishVehicleDataRequest::TelltaleStatus(
                control_types::PublishTelltaleStatus {
                    topic,
                    status: control_types::TellTaleStatus { alert: *value },
                },
            ))
        }
        HarMessage::VehicleSpeed(key, value_i32, value_f32) => {
            let topic = match key.as_str() {
                "VehicleSpeed.VEHICLE_SPEED" | "VehicleSpeed.VEHICLE_SPEED_EXT" => {
                    control_types::VehicleSpeedTopic::VehicleSpeed
                }
                "VehicleSpeed.MAX_SPEED" => control_types::VehicleSpeedTopic::MaxSpeed,
                "VehicleSpeed.SPEEDLIMIT" => control_types::VehicleSpeedTopic::Speedlimit,
                _ => return None,
            };
            Some(control_types::PublishVehicleDataRequest::VehicleSpeed(
                control_types::PublishVehicleSpeed {
                    topic,
                    speed: control_types::VehicleSpeed {
                        precise_speed: *value_f32,
                        speed: *value_i32 as u32,
                    },
                },
            ))
        }
        HarMessage::TirePressure(key, value) => {
            let topic = match key.as_str() {
                "TirePressure.FRONT_LEFT" => control_types::Location::FrontLeft,
                "TirePressure.FRONT_RIGHT" => control_types::Location::FrontRight,
                "TirePressure.REAR_LEFT" => control_types::Location::RearLeft,
                "TirePressure.REAR_RIGHT" => control_types::Location::RearRight,
                "TirePressure.FIFTH_WHEEL" => control_types::Location::FifthWheel,
                _ => return None,
            };
            Some(control_types::PublishVehicleDataRequest::TirePressure(
                control_types::PublishTirePressure {
                    topic,
                    pressure: control_types::TirePressure { pressure: *value },
                },
            ))
        }
        HarMessage::CurrentGear(key, value) => {
            let topic = match key.as_str() {
                "CurrentGear.CURRENT_GEAR" | "CurrentGear.CURRENT_GEAR_EXT" => {
                    control_types::CurrentGearTopic::Gear
                }
                _ => return None,
            };
            let gear = match value {
                Gear::P => control_types::Gear::P,
                Gear::R => control_types::Gear::R,
                Gear::N => control_types::Gear::N,
                Gear::D => control_types::Gear::D,
            };
            Some(control_types::PublishVehicleDataRequest::CurrentGear(
                control_types::PublishCurrentGear {
                    topic,
                    gear: control_types::CurrentGear { gear },
                },
            ))
        }
        HarMessage::EngineRpm(key, value) => {
            let topic = match key.as_str() {
                "EngineRpm.ENGINE_RPM" => control_types::EngineRpmTopic::EngineRpm,
                _ => return None,
            };
            Some(control_types::PublishVehicleDataRequest::EngineRpm(
                control_types::PublishEngineRpm {
                    topic,
                    rpm: control_types::EngineRpm { rpm: *value },
                },
            ))
        }
        HarMessage::RangeRemaining(key, value) => {
            let topic = match key.as_str() {
                "RangeRemaining.RANGE_REMAINING" => {
                    control_types::RangeRemainingTopic::RangeRemaining
                }
                _ => return None,
            };
            Some(control_types::PublishVehicleDataRequest::RangeRemaining(
                control_types::PublishRangeRemaining {
                    topic,
                    status: control_types::RangeRemaining { remaining_range: *value },
                },
            ))
        }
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

    #[test]
    fn test_convert_har_message_to_request_telltale() {
        let msg = HarMessage::TellTaleStatus("TellTaleStatus.PARK_LIGHTS".to_string(), true);
        let req = convert_har_message_to_request(&msg).expect("Failed to convert");
        match req {
            control_types::PublishVehicleDataRequest::TelltaleStatus(r) => {
                assert_eq!(r.topic, control_types::Telltale::ParkLights);
                assert!(r.status.alert);
            }
            _ => panic!("Expected TelltaleStatus, found {:?}", req),
        }
    }

    #[test]
    fn test_convert_har_message_to_request_speed() {
        let msg = HarMessage::VehicleSpeed("VehicleSpeed.VEHICLE_SPEED".to_string(), 100, 100.5);
        let req = convert_har_message_to_request(&msg).expect("Failed to convert");
        match req {
            control_types::PublishVehicleDataRequest::VehicleSpeed(r) => {
                assert_eq!(r.topic, control_types::VehicleSpeedTopic::VehicleSpeed);
                assert_eq!(r.speed.precise_speed, 100.5);
                assert_eq!(r.speed.speed, 100);
            }
            _ => panic!("Expected VehicleSpeed, found {:?}", req),
        }
    }

    #[test]
    fn test_convert_har_message_to_request_tire_pressure() {
        let msg = HarMessage::TirePressure("TirePressure.REAR_LEFT".to_string(), 32);
        let req = convert_har_message_to_request(&msg).expect("Failed to convert");
        match req {
            control_types::PublishVehicleDataRequest::TirePressure(r) => {
                assert_eq!(r.topic, control_types::Location::RearLeft);
                assert_eq!(r.pressure.pressure, 32);
            }
            _ => panic!("Expected TirePressure, found {:?}", req),
        }
    }

    #[test]
    fn test_convert_har_message_to_request_gear() {
        let msg = HarMessage::CurrentGear("CurrentGear.CURRENT_GEAR".to_string(), Gear::D);
        let req = convert_har_message_to_request(&msg).expect("Failed to convert");
        match req {
            control_types::PublishVehicleDataRequest::CurrentGear(r) => {
                assert_eq!(r.topic, control_types::CurrentGearTopic::Gear);
                assert_eq!(r.gear.gear, control_types::Gear::D);
            }
            _ => panic!("Expected CurrentGear, found {:?}", req),
        }
    }
}
