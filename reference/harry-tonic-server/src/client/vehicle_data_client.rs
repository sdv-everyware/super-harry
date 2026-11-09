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

use harry_control_api::vehicle_data::PublishVehicleDataRequest;
use harry_control_api::VehicleDataCallback;
use harry_vehicle_data_grpc::vehicledata::{
    CurrentGear as GrpcCurrentGear, EngineRpm as GrpcEngineRpm, Gear as GrpcGear, TellTaleStatus,
    TirePressure as GrpcTirePressure, VehicleSpeed as GrpcVehicleSpeed,
};
use vehicledata_topics as topics;

use harry_vehicle_data_grpc::com_sdv_google_display_safety_grpc::sdv_vehicle_data_grpc_client::SdvVehicleDataGrpcClient;
use harry_vehicle_data_grpc::com_sdv_google_display_safety_grpc::{
    PublishCurrentGearRequest, PublishEngineRpmRequest, PublishTelltaleStatusRequest,
    PublishTirePressureRequest, PublishVehicleSpeedRequest,
};
use tonic::transport::Channel;

/// A gRPC client for the vehicle data service.
pub struct VehicleDataClient {
    vehicle_data_client: SdvVehicleDataGrpcClient<Channel>,
}

impl VehicleDataClient {
    /// Connects to the vehicle data service.
    pub async fn connect<D>(dst: D) -> Result<Self, tonic::transport::Error>
    where
        D: TryInto<tonic::transport::Endpoint> + Clone,
        D::Error: Into<tonic::codegen::StdError>,
    {
        let vehicle_data_client = SdvVehicleDataGrpcClient::connect(dst).await?;
        Ok(Self { vehicle_data_client })
    }
}

impl VehicleDataCallback for VehicleDataClient {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        tokio::task::block_in_place(|| {
            tokio::runtime::Handle::current().block_on(async {
                let mut client = self.vehicle_data_client.clone();
                match request {
                    PublishVehicleDataRequest::VehicleSpeed(req) => {
                        let grpc_req = PublishVehicleSpeedRequest {
                            topic: match req.topic {
                                harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed => {
                                    topics::VEHICLE_SPEED
                                }
                                harry_control_api::vehicle_data::VehicleSpeedTopic::MaxSpeed => {
                                    topics::MAX_SPEED
                                }
                                harry_control_api::vehicle_data::VehicleSpeedTopic::Speedlimit => {
                                    topics::SPEEDLIMIT
                                }
                            }
                            .to_string(),
                            speed: Some(GrpcVehicleSpeed {
                                precise_speed: req.speed.precise_speed,
                                speed: req.speed.speed,
                            }),
                        };
                        client.publish_vehicle_speed(grpc_req).await.map_err(|e| e.to_string())?;
                    }
                    PublishVehicleDataRequest::TelltaleStatus(req) => {
                        let grpc_req = PublishTelltaleStatusRequest {
                            topic: match req.topic {
                                harry_control_api::vehicle_data::Telltale::OilPressure => {
                                    topics::OIL_PRESSURE
                                }
                                harry_control_api::vehicle_data::Telltale::EngineTemp => {
                                    topics::ENGINE_TEMP
                                }
                                harry_control_api::vehicle_data::Telltale::CheckEngine => {
                                    topics::CHECK_ENGINE
                                }
                                harry_control_api::vehicle_data::Telltale::ChargingFailure => {
                                    topics::CHARGING_FAILURE
                                }
                                harry_control_api::vehicle_data::Telltale::SeatbeltDriver => {
                                    topics::SEATBELT_DRIVER
                                }
                                harry_control_api::vehicle_data::Telltale::SeatbeltPassenger => {
                                    topics::SEATBELT_PASSENGER
                                }
                                harry_control_api::vehicle_data::Telltale::LowTirePressure => {
                                    topics::LOW_TIRE_PRESSURE
                                }
                                harry_control_api::vehicle_data::Telltale::Airbag => topics::AIRBAG,
                                harry_control_api::vehicle_data::Telltale::Abs => topics::ABS,
                                harry_control_api::vehicle_data::Telltale::Brake => topics::BRAKE,
                                harry_control_api::vehicle_data::Telltale::Traction => topics::TRACTION,
                                harry_control_api::vehicle_data::Telltale::FogLights => {
                                    topics::FOG_LIGHTS
                                }
                                harry_control_api::vehicle_data::Telltale::ParkLights => {
                                    topics::PARK_LIGHTS
                                }
                                harry_control_api::vehicle_data::Telltale::Hibeam => topics::HIBEAM,
                                harry_control_api::vehicle_data::Telltale::Lowbeam => topics::LOWBEAM,
                                harry_control_api::vehicle_data::Telltale::TurnSignalLeft => {
                                    topics::TURN_SIGNAL_LEFT
                                }
                                harry_control_api::vehicle_data::Telltale::TurnSignalRight => {
                                    topics::TURN_SIGNAL_RIGHT
                                }
                                harry_control_api::vehicle_data::Telltale::Adas => topics::ADAS,
                                harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed => {
                                    topics::MAX_SPEED_DISPLAYED
                                }
                                harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed => {
                                    topics::SPEED_LIMIT_DISPLAYED
                                }
                                harry_control_api::vehicle_data::Telltale::EmergencyLight => {
                                    topics::EMERGENCY_LIGHT
                                }
                            }
                            .to_string(),
                            status: Some(TellTaleStatus { alert: req.status.alert }),
                        };
                        client.publish_telltale_status(grpc_req).await.map_err(|e| e.to_string())?;
                    }
                    PublishVehicleDataRequest::CurrentGear(req) => {
                        let grpc_req = PublishCurrentGearRequest {
                            topic: match req.topic {
                                harry_control_api::vehicle_data::CurrentGearTopic::Gear => {
                                    topics::CURRENT_GEAR
                                }
                            }
                            .to_string(),
                            gear: Some(GrpcCurrentGear {
                                gear: match req.gear.gear {
                                    harry_control_api::vehicle_data::Gear::P => GrpcGear::P as i32,
                                    harry_control_api::vehicle_data::Gear::R => GrpcGear::R as i32,
                                    harry_control_api::vehicle_data::Gear::N => GrpcGear::N as i32,
                                    harry_control_api::vehicle_data::Gear::D => GrpcGear::D as i32,
                                },
                            }),
                        };
                        client.publish_current_gear(grpc_req).await.map_err(|e| e.to_string())?;
                    }
                    PublishVehicleDataRequest::TirePressure(req) => {
                        let grpc_req = PublishTirePressureRequest {
                            topic: match req.topic {
                                harry_control_api::vehicle_data::Location::FrontLeft => {
                                    topics::FRONT_LEFT
                                }
                                harry_control_api::vehicle_data::Location::FrontRight => {
                                    topics::FRONT_RIGHT
                                }
                                harry_control_api::vehicle_data::Location::RearLeft => topics::REAR_LEFT,
                                harry_control_api::vehicle_data::Location::RearRight => {
                                    topics::REAR_RIGHT
                                }
                                harry_control_api::vehicle_data::Location::FifthWheel => {
                                    topics::FIFTH_WHEEL
                                }
                            }
                            .to_string(),
                            pressure: Some(GrpcTirePressure { pressure: req.pressure.pressure }),
                        };
                        client.publish_tire_pressure(grpc_req).await.map_err(|e| e.to_string())?;
                    }
                    PublishVehicleDataRequest::EngineRpm(req) => {
                        let grpc_req = PublishEngineRpmRequest {
                            topic: match req.topic {
                                harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm => {
                                    topics::ENGINE_RPM
                                }
                            }
                            .to_string(),
                            rpm: Some(GrpcEngineRpm { rpm: req.rpm.rpm }),
                        };
                        client.publish_engine_rpm(grpc_req).await.map_err(|e| e.to_string())?;
                    }
                }
                Ok(())
            })
        })
    }
}
