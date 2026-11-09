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

use async_trait::async_trait;
use har_platform_api::vehicle_data::{VehicleDataType, VehicleDataTypeNew};
use harry_control_api::vehicle_data::{
    CurrentGear, CurrentGearTopic, EngineRpm, EngineRpmTopic, Gear, PublishCurrentGear,
    PublishEngineRpm, PublishTelltaleStatus, PublishVehicleDataRequest, PublishVehicleSpeed,
    TellTaleStatus, Telltale, VehicleSpeed, VehicleSpeedTopic,
};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data::Data;
use harry_vehicle_data_grpc::legacy_vehicledata::vehicle_data_service_server::VehicleDataService;
use harry_vehicle_data_grpc::legacy_vehicledata::{VehicleData, VehicleDataStreamResponse};
use std::pin::Pin;
use std::sync::{Arc, Mutex};
use tokio_stream::wrappers::ReceiverStream;
use tokio_stream::{Stream, StreamExt};
use tonic::{Request, Response, Status, Streaming};

type DataResult<T> = Result<Response<T>, Status>;
type ResponseStream = Pin<Box<dyn Stream<Item = Result<VehicleDataStreamResponse, Status>> + Send>>;

/// A gRPC service that receives vehicle data from a legacy client and publishes it to the
/// `DataCallback`.
///
/// This service is responsible for translating the legacy `VehicleData` format to the new
/// `PublishVehicleDataRequest` format.
pub struct LegacyVehicleDataService<DataCallbackType: DataCallback> {
    callback: Arc<Mutex<DataCallbackType>>,
}

impl<DataCallbackType: DataCallback> LegacyVehicleDataService<DataCallbackType> {
    /// Creates a new `LegacyVehicleDataService`.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback to publish vehicle data to.
    pub fn new(callback: Arc<Mutex<DataCallbackType>>) -> Self {
        Self { callback }
    }

    fn notify_listener(listener: &mut Arc<Mutex<DataCallbackType>>, message: VehicleData) {
        if let Some(data) = message.data {
            let name = message.name;
            let data_point = match data {
                Data::DataBool(data) => bool::vehicle_data_new(name.as_str(), data.data_bool),
                Data::DataI32(data) => i32::vehicle_data_new(name.as_str(), data.data_i32),
                Data::DataU32(data) => u32::vehicle_data_new(name.as_str(), data.data_u32),
                Data::DataF32(data) => f32::vehicle_data_new(name.as_str(), data.data_f32),
                Data::DataF64(data) => f64::vehicle_data_new(name.as_str(), data.data_f64),
                Data::DataU8(data) => u8::vehicle_data_new(name.as_str(), data.data_u8 as u8),
                Data::DataString(data) => String::vehicle_data_new(name.as_str(), data.data_string),
                Data::DataBinary(data) => Vec::vehicle_data_new(name.as_str(), data.data_binary),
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

#[async_trait]
impl<DataCallbackType: DataCallback + Send + 'static> VehicleDataService
    for LegacyVehicleDataService<DataCallbackType>
{
    // Required by VehicleDataService
    type ReceiveVehicleDataStream = ResponseStream;

    /// Receives a stream of vehicle data from a legacy client.
    async fn receive_vehicle_data(
        &self,
        request: Request<Streaming<VehicleData>>,
    ) -> DataResult<ResponseStream> {
        log::info!("Vehicle data client connected");
        let mut listener = self.callback.clone();
        let (response_tx, response_rx) = tokio::sync::mpsc::channel(128);
        let _result = tokio::spawn(async move {
            // The stream must be pinned otherwise it will only receive the first message.
            let mut in_stream = Box::pin(request.into_inner());
            while let Some(result) = in_stream.next().await {
                match result {
                    Ok(message) => {
                        log::trace!("Received message: {:?}", message.name);
                        Self::notify_listener(&mut listener, message);
                    }
                    Err(err) => {
                        log::warn!("error receiving message: {:?}", err);
                    }
                }
            }
            log::info!("Received all messages");
            if let Err(err) = response_tx
                .send(Ok(VehicleDataStreamResponse { message: "done".to_string() }))
                .await
            {
                log::warn!("Error sending response to vehicle data client: {:?}", err);
            }
        });
        let output_stream = ReceiverStream::new(response_rx);
        Ok(Response::new(Box::pin(output_stream) as ResponseStream))
    }
}
