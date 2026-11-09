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

//! This module provides a gRPC service for receiving vehicle data from a legacy client.
use futures_util::{SinkExt, StreamExt};
use grpcio::{DuplexSink, RequestStream, RpcContext, WriteFlags};
use har_platform_api::vehicle_data::{VehicleDataType, VehicleDataTypeNew};
use harry_control_api::vehicle_data::{
    CurrentGear, CurrentGearTopic, EngineRpm, EngineRpmTopic, Gear, PublishCurrentGear,
    PublishEngineRpm, PublishTelltaleStatus, PublishVehicleDataRequest, PublishVehicleSpeed,
    TellTaleStatus, Telltale, VehicleSpeed, VehicleSpeedTopic,
};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::legacy_vehicledata::{VehicleData, VehicleDataStreamResponse};
use harry_vehicle_data_grpc::legacy_vehicledata_grpc::VehicleDataService;
use std::sync::{Arc, Mutex};
use tracing::{error, info, instrument, warn};

/// A gRPC service that receives vehicle data from a legacy client and publishes it to the
/// `DataCallback`.
///
/// This service is responsible for translating the legacy `VehicleData` format to the new
/// `PublishVehicleDataRequest` format.
#[derive(Clone)]
pub struct LegacyVehicleDataService<DataCallbackType: DataCallback> {
    callback: Arc<Mutex<DataCallbackType>>,
}

impl<DataCallbackType: DataCallback> LegacyVehicleDataService<DataCallbackType> {
    /// Creates a new `LegacyVehicleDataService`.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback to publish vehicle data to.
    pub fn new(callback: DataCallbackType) -> Self {
        Self { callback: Arc::new(Mutex::new(callback)) }
    }

    fn notify_listener(listener: &mut Arc<Mutex<DataCallbackType>>, message: VehicleData) {
        if let Some(data) = message.data {
            let name = message.name;
            let data_point = match data {
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataBool(data) => {
                    bool::vehicle_data_new(name.as_str(), data.dataBool)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataI32(data) => {
                    i32::vehicle_data_new(name.as_str(), data.dataI32)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataU32(data) => {
                    u32::vehicle_data_new(name.as_str(), data.dataU32)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataF32(data) => {
                    f32::vehicle_data_new(name.as_str(), data.dataF32)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataF64(data) => {
                    f64::vehicle_data_new(name.as_str(), data.dataF64)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataU8(data) => {
                    u8::vehicle_data_new(name.as_str(), data.dataU8 as u8)
                }
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataString(
                    data,
                ) => String::vehicle_data_new(name.as_str(), data.dataString),
                harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data::DataBinary(
                    data,
                ) => Vec::vehicle_data_new(name.as_str(), data.dataBinary),
                _ => {
                    warn!("Received unknown data type for {}", name);
                    return;
                }
            };
            let listener = listener.lock().expect("Cannot lock listener");
            if let Some(data) = convert_to_new_api(data_point) {
                let send_result = listener.publish_vehicle_data(data);
                if send_result.is_err() {
                    log::warn!("Error sending vehicle data to the reducer: {:?}", send_result);
                }
            }
        } else {
            log::warn!("No data was sent for {}", message.name);
        }
    }
}

/// Converts a legacy `VehicleDataType` to the new `PublishVehicleDataRequest` format.
///
/// This function takes a `VehicleDataType` and converts it to the new `PublishVehicleDataRequest`
/// format. This is necessary to support legacy clients that still use the old data format.
///
/// # Arguments
///
/// * `data_point` - The legacy `VehicleDataType` to convert.
///
/// # Returns
///
/// An `Option` containing the new `PublishVehicleDataRequest` if the conversion was successful,
/// or `None` if the data type is not supported.
fn convert_to_new_api(data_point: VehicleDataType) -> Option<PublishVehicleDataRequest> {
    match data_point {
        VehicleDataType::Bool(fragment) => {
            let telltale = match fragment.name.as_str() {
                "seatbelt_driver" => Telltale::SeatbeltDriver,
                "seatbelt_passenger" => Telltale::SeatbeltPassenger,
                "low_tire_pressure" => Telltale::LowTirePressure,
                "airbag" => Telltale::Airbag,
                "abs" => Telltale::Abs,
                "brake" => Telltale::Brake,
                "traction" => Telltale::Traction,
                "fog_lights" => Telltale::FogLights,
                "park_lights" => Telltale::ParkLights,
                "hibeam" => Telltale::Hibeam,
                "lowbeam" => Telltale::Lowbeam,
                "turn_signal_left" => Telltale::TurnSignalLeft,
                "turn_signal_right" => Telltale::TurnSignalRight,
                "adas" => Telltale::Adas,
                "max_speed_displayed" => Telltale::MaxSpeedDisplayed,
                "speed_limit_displayed" => Telltale::SpeedLimitDisplayed,
                "charging_failure" => Telltale::ChargingFailure,
                "oil_pressure" => Telltale::OilPressure,
                name => {
                    log::warn!("No telltale found for {}", name);
                    return None;
                }
            };
            Some(PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                topic: telltale,
                status: TellTaleStatus { alert: fragment.data },
            }))
        }
        VehicleDataType::I32(fragment) => match fragment.name.as_str() {
            "vehicle_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            "speed_limit" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::Speedlimit,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            "max_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::MaxSpeed,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            name => {
                log::warn!("No vehicle data found for {}", name);
                None
            }
        },
        VehicleDataType::U32(fragment) => match fragment.name.as_str() {
            "engine_rpm" | "EngineRpm" => {
                Some(PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                    topic: EngineRpmTopic::EngineRpm,
                    rpm: EngineRpm { rpm: fragment.data },
                }))
            }
            name => {
                log::warn!("No vehicle data found for {}", name);
                None
            }
        },
        VehicleDataType::F32(fragment) => match fragment.name.as_str() {
            "vehicle_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed { precise_speed: fragment.data, speed: fragment.data as u32 },
            })),
            "speed_limit" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::Speedlimit,
                speed: VehicleSpeed { precise_speed: fragment.data, speed: fragment.data as u32 },
            })),
            "max_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::MaxSpeed,
                speed: VehicleSpeed { precise_speed: fragment.data, speed: fragment.data as u32 },
            })),
            name => {
                log::warn!("No vehicle data found for {}", name);
                None
            }
        },
        VehicleDataType::F64(fragment) => match fragment.name.as_str() {
            "vehicle_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            "speed_limit" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::Speedlimit,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            "max_speed" => Some(PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: VehicleSpeedTopic::MaxSpeed,
                speed: VehicleSpeed {
                    precise_speed: fragment.data as f32,
                    speed: fragment.data as u32,
                },
            })),
            name => {
                log::warn!("No vehicle data found for {}", name);
                None
            }
        },
        VehicleDataType::String(fragment) => match fragment.name.as_str() {
            "vehicle_gear" => {
                let gear = match fragment.data.as_str() {
                    "P" => Gear::P,
                    "R" => Gear::R,
                    "N" => Gear::N,
                    "D" => Gear::D,
                    _ => Gear::P,
                };
                Some(PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                    topic: CurrentGearTopic::Gear,
                    gear: CurrentGear { gear },
                }))
            }
            name => {
                log::warn!("No vehicle data found for {}", name);
                None
            }
        },
        data_point => {
            log::warn!("No vehicle data found for {:?}", data_point);
            None
        }
    }
}

impl<DataCallbackType: DataCallback + Send + Sync + 'static> VehicleDataService
    for LegacyVehicleDataService<DataCallbackType>
{
    /// Receives a stream of vehicle data from a legacy client.
    ///
    /// This function is called by the gRPC server when a client connects to the
    /// `VehicleDataService`. It receives a stream of `VehicleData` messages, converts them to the
    /// new `PublishVehicleDataRequest` format, and publishes them to the `DataCallback`.
    #[instrument(skip_all)]
    fn receive_vehicle_data(
        &mut self,
        ctx: RpcContext,
        mut stream: RequestStream<VehicleData>,
        mut sink: DuplexSink<VehicleDataStreamResponse>,
    ) {
        info!("Vehicle data client connected");
        let mut listener = self.callback.clone();
        ctx.spawn(async move {
            while let Some(message) = stream.next().await {
                match message {
                    Ok(message) => {
                        log::trace!("Received message: {:?}", message.name);
                        Self::notify_listener(&mut listener, message);
                    }
                    Err(e) => error!("Failed to process request: {:?}", e),
                }
            }
            let response =
                VehicleDataStreamResponse { message: "done".to_string(), ..Default::default() };
            let result = sink
                .send((response, WriteFlags::default()))
                .await
                .map_err(|e| error!("failed to reply: {:?}", e));
            if result.is_ok() {
                let _ = sink.close().await;
            }
        });
    }
}
