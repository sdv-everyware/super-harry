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

//! This crate provides a grpcio based grpc implementation for the vehicle data service.
//!
//! This implementation is used by the `harry-grpcio-server` crate to serve the vehicle data
//! service.

use harry_control_api::vehicle_data::{
    CurrentGear, Gear, PublishCurrentGear, PublishEngineRpm, PublishRangeRemaining,
    PublishTelltaleStatus, PublishTirePressure, PublishVehicleDataRequest, PublishVehicleSpeed,
    RangeRemainingTopic, TellTaleStatus, TirePressure, VehicleSpeed,
};

use grpcio::{RpcContext, UnarySink};
use harry_control_api::DataCallback;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishAdasLaneSurfacesRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishAdasObjectsRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishAdasParkingSensorsRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishAdasSplinesRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishAdasSystemStateRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishCurrentGearRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishEngineRpmRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishRangeRemainingRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishTelltaleStatusRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishTirePressureRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishVehicleDataResponse;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishVehicleSpeedRequest;
use harry_vehicle_data_grpc::vehicledata_grpc_service_grpc::SdvVehicleDataGrpc;
use log::{error, warn};
use sdv_mw_clientlib::publish::IntoPublisherAttributes;
use sdv_mw_clientlib::pubsub_descriptor::PublisherDescriptor;
use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_vehicle_data_publisher::PublisherDescriptors;
use std::sync::{Arc, Mutex};
use tracing::instrument;

/// Implements a GRPC server and publishes all incoming requests to the registered callback.
#[derive(Clone)]
pub struct VehicleDataGrpcioService<DataCallbackType: DataCallback + Clone> {
    callback: Arc<Mutex<DataCallbackType>>,
}

fn get_topic_name<Proto: protobuf::Message>(descriptor: &PublisherDescriptor<Proto>) -> String {
    descriptor.to_attributes().expect("Failed to get attributes").get_topic_name().to_string()
}

macro_rules! match_topic {
    ($topic:expr_2021, $( $variant:expr_2021 => $result:expr_2021 ),* $(,)?) => {
        match $topic {
            $( s if s == get_topic_name($variant) => Some($result), )*
            _ => None,
        }
    };
}

impl<DataCallbackType: DataCallback + Clone + Send + Sync + 'static>
    VehicleDataGrpcioService<DataCallbackType>
{
    /// Creates a new GRPC server.
    ///
    /// # Arguments
    ///
    /// * `callback` - The callback that will be used to handle vehicle data requests.
    pub fn new(callback: DataCallbackType) -> Self {
        Self { callback: Arc::new(Mutex::new(callback)) }
    }
}

impl<DataCallbackType: DataCallback + Clone + Send + Sync + 'static> SdvVehicleDataGrpc
    for VehicleDataGrpcioService<DataCallbackType>
{
    /// Publishes the vehicle speed.
    #[instrument(skip_all)]
    fn publish_vehicle_speed(
        &mut self,
        ctx: RpcContext,
        req: PublishVehicleSpeedRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let speed = match req.speed.0 {
                Some(s) => s,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No speed was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_vehicle_speed: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed>::VEHICLE_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed>::MAX_SPEED => harry_control_api::vehicle_data::VehicleSpeedTopic::MaxSpeed,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed>::SPEEDLIMIT => harry_control_api::vehicle_data::VehicleSpeedTopic::Speedlimit,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_vehicle_speed: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_vehicle_speed: {e:?}")
                });
                return;
            };

            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::VehicleSpeed(
                    PublishVehicleSpeed {
                        topic,
                        speed: VehicleSpeed {
                            precise_speed: speed.precise_speed,
                            speed: speed.speed,
                        },
                    },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    // In case of an error we just log it, and return an empty response.
                    error!("publish_vehicle_speed failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_vehicle_speed: {e:?}")
            });
        });
    }

    /// Publishes the telltale status.
    #[instrument(skip_all)]
    fn publish_telltale_status(
        &mut self,
        ctx: RpcContext,
        req: PublishTelltaleStatusRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let status = match req.status.0 {
                Some(s) => s,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No status was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_telltale_status: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::OIL_PRESSURE => harry_control_api::vehicle_data::Telltale::OilPressure,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::ENGINE_TEMP => harry_control_api::vehicle_data::Telltale::EngineTemp,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::CHECK_ENGINE => harry_control_api::vehicle_data::Telltale::CheckEngine,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::CHARGING_FAILURE => harry_control_api::vehicle_data::Telltale::ChargingFailure,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::SEATBELT_DRIVER => harry_control_api::vehicle_data::Telltale::SeatbeltDriver,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::SEATBELT_PASSENGER => harry_control_api::vehicle_data::Telltale::SeatbeltPassenger,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::LOW_TIRE_PRESSURE => harry_control_api::vehicle_data::Telltale::LowTirePressure,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::AIRBAG => harry_control_api::vehicle_data::Telltale::Airbag,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::ABS => harry_control_api::vehicle_data::Telltale::Abs,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::BRAKE => harry_control_api::vehicle_data::Telltale::Brake,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::TRACTION => harry_control_api::vehicle_data::Telltale::Traction,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::FOG_LIGHTS => harry_control_api::vehicle_data::Telltale::FogLights,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::PARK_LIGHTS => harry_control_api::vehicle_data::Telltale::ParkLights,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::HIBEAM => harry_control_api::vehicle_data::Telltale::Hibeam,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::LOWBEAM => harry_control_api::vehicle_data::Telltale::Lowbeam,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::TURN_SIGNAL_LEFT => harry_control_api::vehicle_data::Telltale::TurnSignalLeft,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::TURN_SIGNAL_RIGHT => harry_control_api::vehicle_data::Telltale::TurnSignalRight,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::ADAS => harry_control_api::vehicle_data::Telltale::Adas,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::MAX_SPEED_DISPLAYED => harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::SPEED_LIMIT_DISPLAYED => harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::EMERGENCY_LIGHT => harry_control_api::vehicle_data::Telltale::EmergencyLight,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::OPEN_DOORS => harry_control_api::vehicle_data::Telltale::OpenDoors,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus>::OPEN_TRUNK => harry_control_api::vehicle_data::Telltale::OpenTrunk,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_telltale_status: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_telltale_status: {e:?}")
                });
                return;
            };
            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::TelltaleStatus(
                    PublishTelltaleStatus { topic, status: TellTaleStatus { alert: status.alert } },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    error!("publish_telltale_status failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_telltale_status: {e:?}")
            });
        });
    }

    /// Publishes the current gear.
    #[instrument(skip_all)]
    fn publish_current_gear(
        &mut self,
        ctx: RpcContext,
        req: PublishCurrentGearRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let gear = match req.gear.0 {
                Some(g) => g,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No gear was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_current_gear: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear>::CURRENT_GEAR => harry_control_api::vehicle_data::CurrentGearTopic::Gear,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_current_gear: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_current_gear: {e:?}")
                });
                return;
            };

            let gear_val = match gear.gear.enum_value() {
                Ok(harry_vehicle_data_grpc::vehicledata::Gear::P) => Some(Gear::P),
                Ok(harry_vehicle_data_grpc::vehicledata::Gear::R) => Some(Gear::R),
                Ok(harry_vehicle_data_grpc::vehicledata::Gear::N) => Some(Gear::N),
                Ok(harry_vehicle_data_grpc::vehicledata::Gear::D) => Some(Gear::D),
                _ => None,
            };

            let Some(gear_val) = gear_val else {
                warn!("Received unknown gear for publish_current_gear: {:?}", gear.gear);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown gear: {:?}", gear.gear),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_current_gear: {e:?}")
                });
                return;
            };

            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::CurrentGear(
                    PublishCurrentGear { topic, gear: CurrentGear { gear: gear_val } },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    error!("publish_current_gear failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_current_gear: {e:?}")
            });
        });
    }

    /// Publishes the tire pressure.
    #[instrument(skip_all)]
    fn publish_tire_pressure(
        &mut self,
        ctx: RpcContext,
        req: PublishTirePressureRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let pressure = match req.pressure.0 {
                Some(p) => p,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No pressure was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_tire_pressure: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure>::FRONT_LEFT => harry_control_api::vehicle_data::Location::FrontLeft,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure>::FRONT_RIGHT => harry_control_api::vehicle_data::Location::FrontRight,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure>::REAR_LEFT => harry_control_api::vehicle_data::Location::RearLeft,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure>::REAR_RIGHT => harry_control_api::vehicle_data::Location::RearRight,
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure>::FIFTH_WHEEL => harry_control_api::vehicle_data::Location::FifthWheel,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_tire_pressure: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_tire_pressure: {e:?}")
                });
                return;
            };

            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::TirePressure(
                    PublishTirePressure {
                        topic,
                        pressure: TirePressure { pressure: pressure.pressure },
                    },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    error!("publish_tire_pressure failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_tire_pressure: {e:?}")
            });
        });
    }

    /// Publishes the engine RPM.
    #[instrument(skip_all)]
    fn publish_engine_rpm(
        &mut self,
        ctx: RpcContext,
        req: PublishEngineRpmRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let rpm = match req.rpm.0 {
                Some(r) => r,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No rpm was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_engine_rpm: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm>::ENGINE_RPM => harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_engine_rpm: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_engine_rpm: {e:?}")
                });
                return;
            };

            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::EngineRpm(
                    PublishEngineRpm {
                        topic,
                        rpm: harry_control_api::vehicle_data::EngineRpm { rpm: rpm.rpm },
                    },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    error!("publish_engine_rpm failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_engine_rpm: {e:?}")
            });
        });
    }

    /// Publishes the EV status.
    #[instrument(skip_all)]
    fn publish_range_remaining(
        &mut self,
        ctx: RpcContext,
        req: PublishRangeRemainingRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback = self.callback.clone();
        ctx.spawn(async move {
            let status = match req.status.0 {
                Some(s) => s,
                None => {
                    let status = grpcio::RpcStatus::with_message(
                        grpcio::RpcStatusCode::INVALID_ARGUMENT,
                        "No status was specified".to_string(),
                    );
                    sink.fail(status).await.unwrap_or_else(|e| {
                        error!("Failed to send error response for publish_range_remaining: {e:?}")
                    });
                    return;
                }
            };
            let topic = match_topic!(
                req.topic.as_str(),
                PublisherDescriptors::<oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining>::RANGE_REMAINING => RangeRemainingTopic::RangeRemaining,
            );

            let Some(topic) = topic else {
                warn!("Received unknown topic for publish_range_remaining: {:?}", req.topic);
                let status = grpcio::RpcStatus::with_message(
                    grpcio::RpcStatusCode::INVALID_ARGUMENT,
                    format!("Unknown topic: {:?}", req.topic),
                );
                sink.fail(status).await.unwrap_or_else(|e| {
                    error!("Failed to send error response for publish_range_remaining: {e:?}")
                });
                return;
            };

            let result = {
                let callback = callback.lock().unwrap();
                callback.publish_vehicle_data(PublishVehicleDataRequest::RangeRemaining(
                    PublishRangeRemaining {
                        topic,
                        status: harry_control_api::vehicle_data::RangeRemaining {
                            remaining_range: status.remaining_range,
                        },
                    },
                ))
            };

            let response = match result {
                Ok(_) => PublishVehicleDataResponse::default(),
                Err(err) => {
                    error!("publish_range_remaining failed: {err:?}");
                    PublishVehicleDataResponse::default()
                }
            };
            sink.success(response).await.unwrap_or_else(|e| {
                error!("Failed to send response for publish_range_remaining: {e:?}")
            });
        });
    }

    #[instrument(skip_all)]
    fn publish_adas_objects(
        &mut self,
        ctx: RpcContext,
        req: PublishAdasObjectsRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback_arc = self.callback.clone();
        ctx.spawn(async move {
            let objects = req
                .objects
                .into_iter()
                .map(|obj| harry_control_api::vehicle_data::AdasObject {
                    id: obj.id,
                    class_tag: obj.class_tag,
                    state: crate::adas_mapper::map_object_state(obj.state.unwrap()),
                    position_x: obj.position_x,
                    position_y: obj.position_y,
                    position_z: obj.position_z,
                    heading_rad: obj.heading_rad,
                    confidence: obj.confidence,
                })
                .collect();

            {
                let callback = callback_arc.lock().expect("Cannot lock callback");
                let _ = callback.publish_vehicle_data(
                    harry_control_api::vehicle_data::PublishVehicleDataRequest::AdasObjects(
                        harry_control_api::vehicle_data::PublishAdasObjects { objects },
                    ),
                );
            }
            let _ = sink.success(PublishVehicleDataResponse::default()).await;
        });
    }

    #[instrument(skip_all)]
    fn publish_adas_splines(
        &mut self,
        ctx: RpcContext,
        req: PublishAdasSplinesRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback_arc = self.callback.clone();
        ctx.spawn(async move {
            let splines = req
                .splines
                .into_iter()
                .map(|spline| harry_control_api::vehicle_data::AdasSpline {
                    id: spline.id,
                    semantic_tag: spline.semantic_tag,
                    state: crate::adas_mapper::map_spline_state(spline.state.unwrap()),
                    line_type: crate::adas_mapper::map_line_type(
                        spline.line_type.unwrap(),
                        spline.dash_length,
                    ),
                    points: spline.points.into_iter().map(|p| (p.x, p.y)).collect(),
                    width: spline.width,
                })
                .collect();

            {
                let callback = callback_arc.lock().expect("Cannot lock callback");
                let _ = callback.publish_vehicle_data(
                    harry_control_api::vehicle_data::PublishVehicleDataRequest::AdasSplines(
                        harry_control_api::vehicle_data::PublishAdasSplines { splines },
                    ),
                );
            }
            let _ = sink.success(PublishVehicleDataResponse::default()).await;
        });
    }

    #[instrument(skip_all)]
    fn publish_adas_lane_surfaces(
        &mut self,
        ctx: RpcContext,
        req: PublishAdasLaneSurfacesRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback_arc = self.callback.clone();
        ctx.spawn(async move {
            let surfaces = req
                .surfaces
                .into_iter()
                .map(|surface| harry_control_api::vehicle_data::AdasLaneSurface {
                    id: surface.id,
                    left_points: surface.left_points.into_iter().map(|p| (p.x, p.y)).collect(),
                    right_points: surface.right_points.into_iter().map(|p| (p.x, p.y)).collect(),
                    is_active: surface.is_active,
                })
                .collect();

            {
                let callback = callback_arc.lock().expect("Cannot lock callback");
                let _ = callback.publish_vehicle_data(
                    harry_control_api::vehicle_data::PublishVehicleDataRequest::AdasLaneSurfaces(
                        harry_control_api::vehicle_data::PublishAdasLaneSurfaces { surfaces },
                    ),
                );
            }
            let _ = sink.success(PublishVehicleDataResponse::default()).await;
        });
    }

    #[instrument(skip_all)]
    fn publish_adas_system_state(
        &mut self,
        ctx: RpcContext,
        req: PublishAdasSystemStateRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback_arc = self.callback.clone();
        ctx.spawn(async move {
            {
                let callback = callback_arc.lock().expect("Cannot lock callback");
                if let Some(state) = req.state.into_option() {
                    let system_state = harry_control_api::vehicle_data::AdasSystemState {
                        lateral_control_state: crate::adas_mapper::map_lateral_control_state(
                            state.lateral_control_state.unwrap(),
                        ),
                    };
                    let _ = callback.publish_vehicle_data(
                        harry_control_api::vehicle_data::PublishVehicleDataRequest::AdasSystemState(
                            harry_control_api::vehicle_data::PublishAdasSystemState {
                                state: system_state,
                            },
                        ),
                    );
                }
            }
            let _ = sink.success(PublishVehicleDataResponse::default()).await;
        });
    }

    #[instrument(skip_all)]
    fn publish_adas_parking_sensors(
        &mut self,
        ctx: RpcContext,
        req: PublishAdasParkingSensorsRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        let callback_arc = self.callback.clone();
        ctx.spawn(async move {
            {
                let callback = callback_arc.lock().expect("Cannot lock callback");
                if let Some(sensors) = req.sensors.into_option() {
                    let _ = callback.publish_vehicle_data(
                        harry_control_api::vehicle_data::PublishVehicleDataRequest::AdasParkingSensors(
                            harry_control_api::vehicle_data::PublishAdasParkingSensors {
                                front_sensors: sensors.front_sensors,
                                rear_sensors: sensors.rear_sensors,
                            },
                        ),
                    );
                }
            }
            let _ = sink.success(PublishVehicleDataResponse::default()).await;
        });
    }
}
