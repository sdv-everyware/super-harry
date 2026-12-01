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
    CurrentGear, PublishCurrentGear, PublishEngineRpm, PublishRangeRemaining,
    PublishTelltaleStatus, PublishTirePressure, PublishVehicleDataRequest, PublishVehicleSpeed,
    TirePressure, VehicleSpeed,
};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::com_google_sdv_display_safety_grpc::sdv_vehicle_data_grpc_server::SdvVehicleDataGrpc;
use harry_vehicle_data_grpc::com_google_sdv_display_safety_grpc::{
    PublishAdasLaneSurfacesRequest, PublishAdasObjectsRequest, PublishAdasParkingSensorsRequest,
    PublishAdasSplinesRequest, PublishAdasSystemStateRequest, PublishCurrentGearRequest,
    PublishEngineRpmRequest, PublishRangeRemainingRequest, PublishTelltaleStatusRequest,
    PublishTirePressureRequest, PublishVehicleDataResponse, PublishVehicleSpeedRequest,
};
use harry_vehicle_data_grpc::vehicledata::Gear;
use std::sync::{Arc, Mutex};
use tonic::{Request, Response, Status};
use vehicledata_topics as topics;

/// The running state of the `TonicVehicleDataService`. This struct implements the
/// `SdvVehicleDataGrpc` trait and forwards requests to the given `VehicleDataCallback`.

macro_rules! match_topic {
    ($topic:expr, $( $variant:expr => $result:expr ),* $(,)?) => {
        match $topic {
            $( s if s == $variant => Some($result), )*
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
                    topics::VEHICLE_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed,
                    topics::MAX_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::MaxSpeed,
                    topics::SPEEDLIMIT => harry_control_api::vehicle_data::VehicleSpeedTopic::Speedlimit,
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
            topics::OIL_PRESSURE => harry_control_api::vehicle_data::Telltale::OilPressure,
            topics::ENGINE_TEMP => harry_control_api::vehicle_data::Telltale::EngineTemp,
            topics::CHECK_ENGINE => harry_control_api::vehicle_data::Telltale::CheckEngine,
            topics::CHARGING_FAILURE => harry_control_api::vehicle_data::Telltale::ChargingFailure,
            topics::SEATBELT_DRIVER => harry_control_api::vehicle_data::Telltale::SeatbeltDriver,
            topics::SEATBELT_PASSENGER => harry_control_api::vehicle_data::Telltale::SeatbeltPassenger,
            topics::LOW_TIRE_PRESSURE => harry_control_api::vehicle_data::Telltale::LowTirePressure,
            topics::AIRBAG => harry_control_api::vehicle_data::Telltale::Airbag,
            topics::ABS => harry_control_api::vehicle_data::Telltale::Abs,
            topics::BRAKE => harry_control_api::vehicle_data::Telltale::Brake,
            topics::TRACTION => harry_control_api::vehicle_data::Telltale::Traction,
            topics::FOG_LIGHTS => harry_control_api::vehicle_data::Telltale::FogLights,
            topics::PARK_LIGHTS => harry_control_api::vehicle_data::Telltale::ParkLights,
            topics::HIBEAM => harry_control_api::vehicle_data::Telltale::Hibeam,
            topics::LOWBEAM => harry_control_api::vehicle_data::Telltale::Lowbeam,
            topics::TURN_SIGNAL_LEFT => harry_control_api::vehicle_data::Telltale::TurnSignalLeft,
            topics::TURN_SIGNAL_RIGHT => harry_control_api::vehicle_data::Telltale::TurnSignalRight,
            topics::ADAS => harry_control_api::vehicle_data::Telltale::Adas,
            topics::MAX_SPEED_DISPLAYED => harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed,
            topics::SPEED_LIMIT_DISPLAYED => harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed,
            topics::EMERGENCY_LIGHT => harry_control_api::vehicle_data::Telltale::EmergencyLight,
        ).ok_or_else(|| Status::invalid_argument("Unknown topic"))?;
        let alert =
            req.status.ok_or_else(|| Status::invalid_argument("No alert was specified"))?.alert;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback.publish_vehicle_data(TelltaleStatus(PublishTelltaleStatus {
            topic: telltale,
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

        match callback.publish_vehicle_data(PublishVehicleDataRequest::CurrentGear(
            PublishCurrentGear {
                topic: match_topic!(
                    req.topic.as_str(),
                    topics::CURRENT_GEAR => harry_control_api::vehicle_data::CurrentGearTopic::Gear,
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
            },
        )) {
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
                    topics::FRONT_LEFT => harry_control_api::vehicle_data::Location::FrontLeft,
                    topics::FRONT_RIGHT => harry_control_api::vehicle_data::Location::FrontRight,
                    topics::REAR_LEFT => harry_control_api::vehicle_data::Location::RearLeft,
                    topics::REAR_RIGHT => harry_control_api::vehicle_data::Location::RearRight,
                    topics::FIFTH_WHEEL => harry_control_api::vehicle_data::Location::FifthWheel,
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
                topics::ENGINE_RPM => harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm,
            )
            .ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
            rpm: harry_control_api::vehicle_data::EngineRpm { rpm },
        })) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the remaining range.
    async fn publish_range_remaining(
        &self,
        request: Request<PublishRangeRemainingRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        let req = request.into_inner();
        let status = req
            .status
            .clone()
            .ok_or_else(|| Status::invalid_argument("No status was specified"))?;
        let callback = self.callback.lock().expect("Cannot lock callback");

        match callback
            .publish_vehicle_data(PublishVehicleDataRequest::RangeRemaining(PublishRangeRemaining {
            topic: match_topic!(
                req.topic.as_str(),
                topics::RANGE_REMAINING => harry_control_api::vehicle_data::RangeRemainingTopic::RangeRemaining,
            )
            .ok_or_else(|| Status::invalid_argument("Unknown topic"))?,
            status: harry_control_api::vehicle_data::RangeRemaining { remaining_range: status.remaining_range },
        })) {
            Ok(_) => Ok(Response::new(PublishVehicleDataResponse::default())),
            Err(err) => Err(Status::invalid_argument(err)),
        }
    }

    /// Publishes the ADAS objects (cars, pavement markings, etc).
    async fn publish_adas_objects(
        &self,
        _request: Request<PublishAdasObjectsRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        log::warn!("publish_adas_objects not fully implemented for tonic");
        Ok(Response::new(PublishVehicleDataResponse::default()))
    }

    /// Publishes the ADAS lane lines.
    async fn publish_adas_splines(
        &self,
        _request: Request<PublishAdasSplinesRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        log::warn!("publish_adas_splines not fully implemented for tonic");
        Ok(Response::new(PublishVehicleDataResponse::default()))
    }

    /// Publishes the ADAS lane surfaces.
    async fn publish_adas_lane_surfaces(
        &self,
        _request: Request<PublishAdasLaneSurfacesRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        log::warn!("publish_adas_lane_surfaces not fully implemented for tonic");
        Ok(Response::new(PublishVehicleDataResponse::default()))
    }

    /// Publishes the ADAS system state.
    async fn publish_adas_system_state(
        &self,
        _request: Request<PublishAdasSystemStateRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        log::warn!("publish_adas_system_state not fully implemented for tonic");
        Ok(Response::new(PublishVehicleDataResponse::default()))
    }

    /// Publishes the ADAS parking sensors.
    async fn publish_adas_parking_sensors(
        &self,
        _request: Request<PublishAdasParkingSensorsRequest>,
    ) -> Result<Response<PublishVehicleDataResponse>, Status> {
        log::warn!("publish_adas_parking_sensors not fully implemented for tonic");
        Ok(Response::new(PublishVehicleDataResponse::default()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry_control_api::debug::*;
    use harry_control_api::driver_ui::*;
    use harry_control_api::{DebugCallback, DriverUiCallback, VehicleDataCallback};
    use std::sync::Mutex;

    #[derive(Clone)]
    struct MockCallback {
        published: Arc<Mutex<Vec<PublishVehicleDataRequest>>>,
    }

    impl VehicleDataCallback for MockCallback {
        fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
            self.published.lock().unwrap().push(request);
            Ok(())
        }
    }

    impl DriverUiCallback for MockCallback {
        fn heartbeat(&self, _request: HeartbeatRequest) -> Result<HeartbeatResponse, String> {
            Ok(HeartbeatResponse::default())
        }
        fn document_switched(
            &self,
            _request: DocumentSwitchedRequest,
        ) -> Result<DocumentSwitchedResponse, String> {
            Ok(DocumentSwitchedResponse::default())
        }
        fn document_updated(
            &self,
            _request: DocumentUpdatedRequest,
        ) -> Result<DocumentUpdatedResponse, String> {
            Ok(DocumentUpdatedResponse::default())
        }
        fn design_token_update(
            &self,
            _request: DesignTokenUpdateRequest,
        ) -> Result<DesignTokenUpdateResponse, String> {
            Ok(DesignTokenUpdateResponse::default())
        }
        fn locale_update(
            &self,
            _request: LocaleUpdateRequest,
        ) -> Result<LocaleUpdateResponse, String> {
            Ok(LocaleUpdateResponse::default())
        }
        fn change_variant(
            &self,
            _request: ChangeVariantRequest,
        ) -> Result<ChangeVariantResponse, String> {
            Ok(ChangeVariantResponse::default())
        }
        fn change_container_configuration(
            &self,
            _request: ChangeContainerConfigurationRequest,
        ) -> Result<ChangeContainerConfigurationResponse, String> {
            Ok(ChangeContainerConfigurationResponse::default())
        }
    }

    impl DebugCallback for MockCallback {
        fn move_buggy(&self, _request: MoveBuggyRequest) -> Result<DebugResponse, String> {
            Ok(DebugResponse { status: DebugResponseStatus::StatusOk })
        }
        fn set_debug_outlines(
            &self,
            _request: SetDebugOutlinesRequest,
        ) -> Result<DebugResponse, String> {
            Ok(DebugResponse { status: DebugResponseStatus::StatusOk })
        }
    }

    #[tokio::test]
    async fn test_publish_vehicle_speed() {
        let published_items = Arc::new(Mutex::new(Vec::new()));
        let mock = MockCallback { published: published_items.clone() };
        let service = VehicleDataService::new(Arc::new(Mutex::new(mock)));

        let grpc_req = tonic::Request::new(PublishVehicleSpeedRequest {
            topic: topics::VEHICLE_SPEED.to_string(),
            speed: Some(harry_vehicle_data_grpc::vehicledata::VehicleSpeed {
                precise_speed: 65.4,
                speed: 65,
            }),
        });

        let res = service.publish_vehicle_speed(grpc_req).await;
        assert!(res.is_ok());

        let guard = published_items.lock().unwrap();
        assert_eq!(guard.len(), 1);
        match &guard[0] {
            PublishVehicleDataRequest::VehicleSpeed(data) => {
                assert_eq!(data.speed.precise_speed, 65.4);
            }
            _ => panic!("Incorrect payload match"),
        }
    }
}
