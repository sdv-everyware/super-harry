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

//! A grpcio based client implementation.

use crate::channel::build_channel;
use harry_control_api::vehicle_data::PublishVehicleDataRequest;
use harry_control_api::VehicleDataCallback;
use harry_vehicle_data_grpc::vehicle_tire::TirePressure as GrpcTirePressure;
use harry_vehicle_data_grpc::vehicledata as grpc_types;
use harry_vehicle_data_grpc::vehicledata::{
    CurrentGear as GrpcCurrentGear, EngineRpm as GrpcEngineRpm, Gear as GrpcGear,
    RangeRemaining as GrpcRangeRemaining, TellTaleStatus as GrpcTellTaleStatus,
    VehicleSpeed as GrpcVehicleSpeed,
};
use harry_vehicle_data_grpc::vehicledata_grpc_service::{
    PublishAdasLaneSurfacesRequest, PublishAdasObjectsRequest, PublishAdasParkingSensorsRequest,
    PublishAdasSplinesRequest, PublishAdasSystemStateRequest, PublishCurrentGearRequest,
    PublishEngineRpmRequest, PublishRangeRemainingRequest, PublishTelltaleStatusRequest,
    PublishTirePressureRequest, PublishVehicleSpeedRequest,
};
use harry_vehicle_data_grpc::vehicledata_grpc_service_grpc::SdvVehicleDataGrpcClient;
use protobuf::MessageField;
use sdv_mw_clientlib::publish::IntoPublisherAttributes;
use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_vehicle_data_publisher::PublisherDescriptors;

/// A gRPC client for the vehicle data service.
pub struct VehicleDataGrpcioClient {
    client: SdvVehicleDataGrpcClient,
}

impl VehicleDataGrpcioClient {
    /// Connects to the vehicle data service.
    pub fn connect(dst: &str) -> Self {
        Self::with_channel(build_channel().connect(dst))
    }

    /// Connects to the vehicle data service via the given channel.
    pub fn with_channel(channel: grpcio::Channel) -> Self {
        let client = SdvVehicleDataGrpcClient::new(channel);
        Self { client }
    }
}

fn get_topic_name<Proto: protobuf::Message>(
    descriptor: &sdv_mw_clientlib::pubsub_descriptor::PublisherDescriptor<Proto>,
) -> String {
    descriptor.to_attributes().expect("Failed to get attributes").get_topic_name().to_string()
}

impl VehicleDataCallback for VehicleDataGrpcioClient {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        match request {
            PublishVehicleDataRequest::VehicleSpeed(req) => {
                let grpc_req = PublishVehicleSpeedRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed,
                                >::VEHICLE_SPEED,
                            )
                        }
                        harry_control_api::vehicle_data::VehicleSpeedTopic::MaxSpeed => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed,
                                >::MAX_SPEED,
                            )
                        }
                        harry_control_api::vehicle_data::VehicleSpeedTopic::Speedlimit => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed,
                                >::SPEEDLIMIT,
                            )
                        }
                    },
                    speed: MessageField::some(GrpcVehicleSpeed {
                        precise_speed: req.speed.precise_speed,
                        speed: req.speed.speed,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client.publish_vehicle_speed(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::TelltaleStatus(req) => {
                let grpc_req = PublishTelltaleStatusRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::Telltale::OilPressure => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::OIL_PRESSURE,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::EngineTemp => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::ENGINE_TEMP,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::CheckEngine => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::CHECK_ENGINE,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::ChargingFailure => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::CHARGING_FAILURE,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::SeatbeltDriver => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::SEATBELT_DRIVER,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::SeatbeltPassenger => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::SEATBELT_PASSENGER,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::LowTirePressure => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::LOW_TIRE_PRESSURE,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Airbag => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::AIRBAG,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Abs => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::ABS,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Brake => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::BRAKE,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Traction => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::TRACTION,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::FogLights => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::FOG_LIGHTS,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::ParkLights => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::PARK_LIGHTS,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Hibeam => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::HIBEAM,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Lowbeam => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::LOWBEAM,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::TurnSignalLeft => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::TURN_SIGNAL_LEFT,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::TurnSignalRight => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::TURN_SIGNAL_RIGHT,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::Adas => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::ADAS,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::MaxSpeedDisplayed => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::MAX_SPEED_DISPLAYED,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::SpeedLimitDisplayed => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::SPEED_LIMIT_DISPLAYED,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::EmergencyLight => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::EMERGENCY_LIGHT,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::OpenDoors => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::OPEN_DOORS,
                            )
                        }
                        harry_control_api::vehicle_data::Telltale::OpenTrunk => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus,
                                >::OPEN_TRUNK,
                            )
                        }
                    },
                    status: MessageField::some(GrpcTellTaleStatus {
                        alert: req.status.alert,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client
                    .publish_telltale_status(&grpc_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::CurrentGear(req) => {
                let grpc_req = PublishCurrentGearRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::CurrentGearTopic::Gear => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear,
                            >::CURRENT_GEAR,
                        ),
                    },
                    gear: MessageField::some(GrpcCurrentGear {
                        gear: (match req.gear.gear {
                            harry_control_api::vehicle_data::Gear::P => GrpcGear::P,
                            harry_control_api::vehicle_data::Gear::R => GrpcGear::R,
                            harry_control_api::vehicle_data::Gear::N => GrpcGear::N,
                            harry_control_api::vehicle_data::Gear::D => GrpcGear::D,
                        })
                        .into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client.publish_current_gear(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::TirePressure(req) => {
                let grpc_req = PublishTirePressureRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::Location::FrontLeft => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure,
                            >::FRONT_LEFT,
                        ),
                        harry_control_api::vehicle_data::Location::FrontRight => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure,
                            >::FRONT_RIGHT,
                        ),
                        harry_control_api::vehicle_data::Location::RearLeft => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure,
                            >::REAR_LEFT,
                        ),
                        harry_control_api::vehicle_data::Location::RearRight => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure,
                            >::REAR_RIGHT,
                        ),
                        harry_control_api::vehicle_data::Location::FifthWheel => get_topic_name(
                            PublisherDescriptors::<
                                oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure,
                            >::FIFTH_WHEEL,
                        ),
                    },
                    pressure: MessageField::some(GrpcTirePressure {
                        pressure: req.pressure.pressure,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client.publish_tire_pressure(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::EngineRpm(req) => {
                let grpc_req = PublishEngineRpmRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm,
                                >::ENGINE_RPM,
                            )
                        }
                    },
                    rpm: MessageField::some(GrpcEngineRpm {
                        rpm: req.rpm.rpm,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client.publish_engine_rpm(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::RangeRemaining(req) => {
                let grpc_req = PublishRangeRemainingRequest {
                    topic: match req.topic {
                        harry_control_api::vehicle_data::RangeRemainingTopic::RangeRemaining => {
                            get_topic_name(
                                PublisherDescriptors::<
                                    oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining,
                                >::RANGE_REMAINING,
                            )
                        }
                    },
                    status: MessageField::some(GrpcRangeRemaining {
                        remaining_range: req.status.remaining_range,
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client
                    .publish_range_remaining(&grpc_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::AdasObjects(req) => {
                let grpc_req = PublishAdasObjectsRequest {
                    objects: req.objects.into_iter().map(|obj| grpc_types::AdasObject {
                        id: obj.id,
                        class_tag: obj.class_tag,
                        state: match obj.state {
                            harry_control_api::vehicle_data::AdasObjectState::Normal => grpc_types::AdasObjectState::ADAS_OBJECT_STATE_NORMAL,
                            harry_control_api::vehicle_data::AdasObjectState::Lead => grpc_types::AdasObjectState::ADAS_OBJECT_STATE_LEAD,
                            harry_control_api::vehicle_data::AdasObjectState::Warning => grpc_types::AdasObjectState::ADAS_OBJECT_STATE_WARNING,
                            harry_control_api::vehicle_data::AdasObjectState::InBlindspotLeft => grpc_types::AdasObjectState::ADAS_OBJECT_STATE_IN_BLINDSPOT_LEFT,
                            harry_control_api::vehicle_data::AdasObjectState::InBlindspotRight => grpc_types::AdasObjectState::ADAS_OBJECT_STATE_IN_BLINDSPOT_RIGHT,
                        }.into(),
                        position_x: obj.position_x,
                        position_y: obj.position_y,
                        position_z: obj.position_z,
                        heading_rad: obj.heading_rad,
                        confidence: obj.confidence,
                        ..Default::default()
                    }).collect(),
                    ..Default::default()
                };
                self.client.publish_adas_objects(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::AdasSplines(req) => {
                let grpc_req = PublishAdasSplinesRequest {
                    splines: req
                        .splines
                        .into_iter()
                        .map(|spline| grpc_types::AdasSpline {
                            id: spline.id,
                            semantic_tag: spline.semantic_tag,
                            state: match spline.state {
                                harry_control_api::vehicle_data::AdasSplineState::Normal => {
                                    grpc_types::AdasSplineState::ADAS_SPLINE_STATE_NORMAL
                                }
                                harry_control_api::vehicle_data::AdasSplineState::Active => {
                                    grpc_types::AdasSplineState::ADAS_SPLINE_STATE_ACTIVE
                                }
                                harry_control_api::vehicle_data::AdasSplineState::Warning => {
                                    grpc_types::AdasSplineState::ADAS_SPLINE_STATE_WARNING
                                }
                            }
                            .into(),
                            line_type: match spline.line_type {
                                harry_control_api::vehicle_data::AdasLineType::Solid => {
                                    grpc_types::AdasLineType::ADAS_LINE_TYPE_SOLID
                                }
                                harry_control_api::vehicle_data::AdasLineType::Dashed(_) => {
                                    grpc_types::AdasLineType::ADAS_LINE_TYPE_DASHED
                                }
                                harry_control_api::vehicle_data::AdasLineType::DoubleSolid => {
                                    grpc_types::AdasLineType::ADAS_LINE_TYPE_DOUBLE_SOLID
                                }
                                harry_control_api::vehicle_data::AdasLineType::BottsDots => {
                                    grpc_types::AdasLineType::ADAS_LINE_TYPE_BOTTS_DOTS
                                }
                            }
                            .into(),
                            dash_length: match spline.line_type {
                                harry_control_api::vehicle_data::AdasLineType::Dashed(len) => len,
                                _ => 0,
                            },
                            points: spline
                                .points
                                .into_iter()
                                .map(|p| grpc_types::Point2D {
                                    x: p.0,
                                    y: p.1,
                                    ..Default::default()
                                })
                                .collect(),
                            width: spline.width,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                };
                self.client.publish_adas_splines(&grpc_req).map(|_| ()).map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::AdasLaneSurfaces(req) => {
                let grpc_req = PublishAdasLaneSurfacesRequest {
                    surfaces: req
                        .surfaces
                        .into_iter()
                        .map(|s| grpc_types::AdasLaneSurface {
                            id: s.id,
                            left_points: s
                                .left_points
                                .into_iter()
                                .map(|p| grpc_types::Point2D {
                                    x: p.0,
                                    y: p.1,
                                    ..Default::default()
                                })
                                .collect(),
                            right_points: s
                                .right_points
                                .into_iter()
                                .map(|p| grpc_types::Point2D {
                                    x: p.0,
                                    y: p.1,
                                    ..Default::default()
                                })
                                .collect(),
                            is_active: s.is_active,
                            ..Default::default()
                        })
                        .collect(),
                    ..Default::default()
                };
                self.client
                    .publish_adas_lane_surfaces(&grpc_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::AdasSystemState(req) => {
                let grpc_req = PublishAdasSystemStateRequest {
                    state: MessageField::some(grpc_types::AdasSystemState {
                        lateral_control_state: match req.state.lateral_control_state {
                            harry_control_api::vehicle_data::LateralControlState::Unavailable => {
                                grpc_types::LateralControlState::LATERAL_CONTROL_STATE_UNAVAILABLE
                            }
                            harry_control_api::vehicle_data::LateralControlState::Available => {
                                grpc_types::LateralControlState::LATERAL_CONTROL_STATE_AVAILABLE
                            }
                            harry_control_api::vehicle_data::LateralControlState::Engaged => {
                                grpc_types::LateralControlState::LATERAL_CONTROL_STATE_ENGAGED
                            }
                        }
                        .into(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client
                    .publish_adas_system_state(&grpc_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
            PublishVehicleDataRequest::AdasParkingSensors(req) => {
                let grpc_req = PublishAdasParkingSensorsRequest {
                    sensors: MessageField::some(grpc_types::AdasParkingSensors {
                        front_sensors: req.front_sensors.clone(),
                        rear_sensors: req.rear_sensors.clone(),
                        ..Default::default()
                    }),
                    ..Default::default()
                };
                self.client
                    .publish_adas_parking_sensors(&grpc_req)
                    .map(|_| ())
                    .map_err(|e| e.to_string())
            }
        }
    }
}
