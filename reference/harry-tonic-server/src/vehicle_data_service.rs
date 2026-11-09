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
use harry_control_api::vehicle_data::PublishVehicleDataRequest::TelltaleStatus;
use harry_control_api::vehicle_data::{
    CurrentGear, PublishCurrentGear, PublishEngineRpm, PublishTelltaleStatus, PublishTirePressure,
    PublishVehicleDataRequest, PublishVehicleSpeed, TirePressure, VehicleSpeed,
};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::com_sdv_google_display_safety_grpc::sdv_vehicle_data_grpc_server::SdvVehicleDataGrpc;
use harry_vehicle_data_grpc::com_sdv_google_display_safety_grpc::{
    PublishCurrentGearRequest, PublishEngineRpmRequest, PublishTelltaleStatusRequest,
    PublishTirePressureRequest, PublishVehicleDataResponse, PublishVehicleSpeedRequest,
};
use harry_vehicle_data_grpc::vehicledata::{
    CurrentGearTopic, EngineRpmTopic, Gear, Location, Telltale, VehicleSpeedTopic,
};
use sdv_mw_rs_com_sdv_google_display_safety_har_sdv_vehicle_data_publisher::publisher::Channel as Variant;
use std::sync::{Arc, Mutex};
use tonic::{Request, Response, Status};

/// The running state of the `TonicVehicleDataService`. This struct implements the
/// `SdvVehicleDataGrpc` trait and forwards requests to the given `VehicleDataCallback`.

macro_rules! match_topic {
    ($topic:expr, $( $variant:expr => $result:expr ),* $(,)?) => {
        match $topic {
            $( s if s == $variant.name => Some($result), )*
            _ => None,
        }
    };
}

pub struct VehicleDataService<DataCallbackType: DataCallback> {
    callback: Arc<Mutex<DataCallbackType>>,
}

impl<DataCallbackType: DataCallback> VehicleDataService<DataCallbackType> {
    pub fn new(callback: Arc<Mutex<DataCallbackType>>) -> Self {
        Self { callback }
    }
}

#[async_trait]
impl<DataCallbackType: DataCallback + Send + 'static> SdvVehicleDataGrpc
    for VehicleDataService<DataCallbackType>
{
    /// Publishes the vehicle speed to the `VehicleDataCallback`.
    async fn publish_vehicle_speed(
        &self,
        request: Request<PublishVehicleSpeedRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let speed =
            req.speed.clone().ok_or_else(|| Status::invalid_argument("No speed was specified"))?;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback.publish_vehicle_data(PublishVehicleDataRequest::VehicleSpeed(
            PublishVehicleSpeed {
                topic: match_topic!(
                    req.topic.as_str(),
                    Variant::VEHICLE_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed,
                    Variant::MAX_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::MaxSpeed,
                    Variant::SPEEDLIMIT => harry_control_api::vehicle_data::VehicleSpeedTopic::Speedlimit,
                ).ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
                speed: VehicleSpeed { precise_speed: speed.precise_speed, speed: speed.speed },
            },
        )) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the telltale status to the `VehicleDataCallback`.
    async fn publish_telltale_status(
        &self,
        request: Request<PublishTelltaleStatusRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let telltale = match_topic!(
            req.topic.as_str(),
            Variant::OIL_PRESSURE => harry_control_api::vehicle_data::Telltale::OilPressure,
            Variant::ENGINE_TEMP => harry_control_api::vehicle_data::Telltale::EngineTemp,
            Variant::CHECK_ENGINE => harry_control_api::vehicle_data::Telltale::CheckEngine,
            Variant::CHARGING_FAILURE => harry_control_api::vehicle_data::Telltale::ChargingFailure,
            Variant::SEATBELT_DRIVER => harry_control_api::vehicle_data::Telltale::SeatbeltDriver,
            Variant::SEATBELT_PASSENGER => harry_control_api::vehicle_data::Telltale::SeatbeltPassenger,
            Variant::LOW_TIRE_PRESSURE => harry_control_api::vehicle_data::Telltale::LowTirePressure,
            Variant::AIRBAG => harry_control_api::vehicle_data::Telltale::Airbag,
            Variant::ABS => harry_control_api::vehicle_data::Telltale::Abs,
            Variant::BRAKE => harry_control_api::vehicle_data::Telltale::Brake,
            Variant::TRACTION => harry_control_api::vehicle_data::Telltale::Traction,
            Variant::FOG_LIGHTS => harry_control_api::vehicle_data::Telltale::FogLights,
            Variant::PARK_LIGHTS => harry_control_api::vehicle_data::Telltale::ParkLights,
            Variant::HIBEAM => harry_control_api::vehicle_data::Telltale::Hibeam,
            Variant::LOWBEAM => harry_control_api::vehicle_data::Telltale::Lowbeam,
            Variant::TURN_SIGNAL_LEFT => harry_control_api::vehicle_data::Telltale::TurnSignalLeft,
            Variant::TURN_SIGNAL_RIGHT => harry_control_api::vehicle_data::Telltale::TurnSignalRight,
            Variant::ADAS => harry_control_api::vehicle_data::Telltale::Adas,
            Variant::MAX_SPEED_DISPLAYED => harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed,
            Variant::SPEED_LIMIT_DISPLAYED => harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed,
            Variant::EMERGENCY_LIGHT => harry_control_api::vehicle_data::Telltale::EmergencyLight,
        ).ok_or_else(|| Status::invalid_argument("Unknown topic"))?;
        let alert =
            req.status.ok_or_else(|| Status::invalid_argument("No alert was specified"))?.alert;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback.publish_vehicle_data(TelltaleStatus(PublishTelltaleStatus {
            topic: match telltale {
                Telltale::OilPressure => harry_control_api::vehicle_data::Telltale::OilPressure,
                Telltale::EngineTemp => harry_control_api::vehicle_data::Telltale::EngineTemp,
                Telltale::CheckEngine => harry_control_api::vehicle_data::Telltale::CheckEngine,
                Telltale::ChargingFailure => {
                    harry_control_api::vehicle_data::Telltale::ChargingFailure
                }
                Telltale::SeatbeltDriver => {
                    harry_control_api::vehicle_data::Telltale::SeatbeltDriver
                }
                Telltale::SeatbeltPassenger => {
                    harry_control_api::vehicle_data::Telltale::SeatbeltPassenger
                }
                Telltale::LowTirePressure => {
                    harry_control_api::vehicle_data::Telltale::LowTirePressure
                }
                Telltale::Airbag => harry_control_api::vehicle_data::Telltale::Airbag,
                Telltale::Abs => harry_control_api::vehicle_data::Telltale::Abs,
                Telltale::Brake => harry_control_api::vehicle_data::Telltale::Brake,
                Telltale::Traction => harry_control_api::vehicle_data::Telltale::Traction,
                Telltale::FogLights => harry_control_api::vehicle_data::Telltale::FogLights,
                Telltale::ParkLights => harry_control_api::vehicle_data::Telltale::ParkLights,
                Telltale::Hibeam => harry_control_api::vehicle_data::Telltale::Hibeam,
                Telltale::Lowbeam => harry_control_api::vehicle_data::Telltale::Lowbeam,
                Telltale::TurnSignalLeft => {
                    harry_control_api::vehicle_data::Telltale::TurnSignalLeft
                }
                Telltale::TurnSignalRight => {
                    harry_control_api::vehicle_data::Telltale::TurnSignalRight
                }
                Telltale::Adas => harry_control_api::vehicle_data::Telltale::Adas,
                Telltale::MaxSpeedDisplayed => {
                    harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed
                }
                Telltale::SpeedLimitDisplayed => {
                    harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed
                }
                Telltale::EmergencyLight => {
                    harry_control_api::vehicle_data::Telltale::EmergencyLight
                }
            },
            status: harry_control_api::vehicle_data::TellTaleStatus { alert },
        })) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the current gear to the `VehicleDataCallback`.
    async fn publish_current_gear(
        &self,
        request: Request<PublishCurrentGearRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let gear = req
            .gear
            .clone()
            .ok_or_else(|| Status::invalid_argument("No pressure was specified"))?
            .gear();
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback
            .publish_vehicle_data(PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
            topic: match_topic!(
                req.topic.as_str(),
                Variant::CURRENT_GEAR => harry_control_api::vehicle_data::CurrentGearTopic::Gear,
            )
            .ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
            gear: CurrentGear {
                gear: match gear {
                    Gear::P => harry_control_api::vehicle_data::Gear::P,
                    Gear::R => harry_control_api::vehicle_data::Gear::R,
                    Gear::N => harry_control_api::vehicle_data::Gear::N,
                    Gear::D => harry_control_api::vehicle_data::Gear::D,
                },
            },
        })) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the tire pressure to the `VehicleDataCallback`.
    async fn publish_tire_pressure(
        &self,
        request: Request<PublishTirePressureRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let pressure = req
            .pressure
            .clone()
            .ok_or_else(|| Status::invalid_argument("No pressure was specified"))?;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback.publish_vehicle_data(PublishVehicleDataRequest::TirePressure(
            PublishTirePressure {
                topic: match_topic!(
                    req.topic.as_str(),
                    Variant::FRONT_LEFT => harry_control_api::vehicle_data::Location::FrontLeft,
                    Variant::FRONT_RIGHT => harry_control_api::vehicle_data::Location::FrontRight,
                    Variant::REAR_LEFT => harry_control_api::vehicle_data::Location::RearLeft,
                    Variant::REAR_RIGHT => harry_control_api::vehicle_data::Location::RearRight,
                    Variant::FIFTH_WHEEL => harry_control_api::vehicle_data::Location::FifthWheel,
                )
                .ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
                pressure: TirePressure { pressure: pressure.pressure },
            },
        )) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the engine RPM to the `VehicleDataCallback`.
    async fn publish_engine_rpm(
        &self,
        request: Request<PublishEngineRpmRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let rpm = req
            .rpm
            .clone()
            .ok_or_else(|| Status::invalid_argument("No pressure was specified"))?
            .rpm;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback
            .publish_vehicle_data(PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
            topic: match_topic!(
                req.topic.as_str(),
                Variant::ENGINE_RPM => harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm,
            )
            .ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
            rpm: harry_control_api::vehicle_data::EngineRpm { rpm },
        })) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }
}
