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

//! Vehicle data publisher service bundle (reference implementation).
//!
//! This is an SDV Data Tunnel based vehicle data publisher in a service bundle,
//! exposing a GRPC server to control the data sent to the data tunnel.
//!
//! This is a reference implementation: a vehicle would probably receive
//! vehicle data from the vehicle hardware.

use crate::grpc_server::VehicleDataGrpcServer;
use async_trait::async_trait;
use grpcio::ChannelBuilder;
use grpcio::EnvBuilder;
use grpcio::ResourceQuota;
use grpcio::Server;
use grpcio::ServerBuilder;
use grpcio::ServerCredentials;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundle;
use har_sdv_service_bundle_common::async_service_bundle::AsyncServiceBundleLauncher;
use har_tracing_common::har_tracing::HarTracing;
use harry_vehicle_data_grpc::vehicledata_grpc_service_grpc::*;
use log::info;
use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed;
use sdv::mw::clientlib::publish::IntoPublisherAttributes;
use sdv::mw::Communicate;
use sdv::mw::Publisher;
use sdv::status::SdvStatus;
use sdv_mw_rs_com_google_sdv_display_safety_har_sdv_vehicle_data_publisher::PublisherDescriptors;
use tracing::instrument;

use std::sync::Arc;
use tokio::sync::Mutex;
use tokio_util::sync::CancellationToken;

mod grpc_server;
mod model;

const GRPC_ADDRESS: &str = "0.0.0.0:7002";

/// Service bundle struct definition.
pub struct HarSdvVehicleDataPublisher {
    comms: Arc<dyn Communicate>,
}

/// Contains the publishers

#[derive(Clone)]
pub struct HarryVehicleDataPublishers {
    /// Maps a telltale topic (e.g. "oil-pressure") to its Publisher.
    pub(crate) telltale_map:
        std::collections::HashMap<String, Arc<Mutex<Publisher<TellTaleStatus>>>>,
    /// Maps a vehicle speed topic (e.g. "vehicle-speed") to its Publisher.
    pub(crate) speed_map: std::collections::HashMap<String, Arc<Mutex<Publisher<VehicleSpeed>>>>,
    /// Maps a tire pressure topic (e.g. "front-left") to its Publisher.
    pub(crate) tire_pressure_map:
        std::collections::HashMap<String, Arc<Mutex<Publisher<TirePressure>>>>,
    /// Single gear publisher, mapped by topic name string.
    pub(crate) gear_map: std::collections::HashMap<String, Arc<Mutex<Publisher<CurrentGear>>>>,
    /// Single engine RPM publisher, mapped by topic name string.
    pub(crate) engine_rpm_map: std::collections::HashMap<String, Arc<Mutex<Publisher<EngineRpm>>>>,
    /// Single EV status publisher, mapped by topic name string.
    pub(crate) range_remaining_map:
        std::collections::HashMap<String, Arc<Mutex<Publisher<RangeRemaining>>>>,
}

fn get_topic_name<Proto: protobuf::Message>(
    descriptor: &sdv::mw::clientlib::pubsub_descriptor::PublisherDescriptor<Proto>,
) -> String {
    descriptor.to_attributes().expect("Failed to get attributes").get_topic_name().to_string()
}

impl HarryVehicleDataPublishers {
    /// Publish a vehicle speed update.
    #[instrument(skip_all)]
    pub async fn vehicle_speed_publish(&self, speed_type: String, speed: VehicleSpeed) {
        if let Some(publisher) = self.speed_map.get(&speed_type) {
            Self::publish_locked(publisher.clone(), speed).await;
        } else {
            log::warn!("Unknown vehicle speed topic: {}", speed_type);
        }
    }

    /// Publish a vehicle telltale update
    #[instrument(skip_all)]
    pub async fn tell_tale_status_publish(&self, telltale: String, status: TellTaleStatus) {
        if let Some(publisher) = self.telltale_map.get(&telltale) {
            Self::publish_locked(publisher.clone(), status).await;
        } else {
            log::warn!("Unknown telltale topic: {}", telltale);
        }
    }

    /// Publish a gear update.
    #[instrument(skip_all)]
    pub async fn current_gear_publish(&self, gear: CurrentGear) {
        let topic = get_topic_name(PublisherDescriptors::<CurrentGear>::CURRENT_GEAR);
        if let Some(publisher) = self.gear_map.get(&topic) {
            Self::publish_locked(publisher.clone(), gear).await;
        }
    }

    /// Publish a tire pressure update
    #[instrument(skip_all)]
    pub async fn tire_pressure_publish(&self, location: String, pressure: TirePressure) {
        if let Some(publisher) = self.tire_pressure_map.get(&location) {
            Self::publish_locked(publisher.clone(), pressure).await;
        } else {
            log::warn!("Unknown tire pressure topic: {}", location);
        }
    }

    /// Publish an engine RPM update.
    #[instrument(skip_all)]
    pub async fn engine_rpm_publish(&self, rpm: EngineRpm) {
        let topic = get_topic_name(PublisherDescriptors::<EngineRpm>::ENGINE_RPM);
        if let Some(publisher) = self.engine_rpm_map.get(&topic) {
            Self::publish_locked(publisher.clone(), rpm).await;
        }
    }

    /// Publishes a remaining range update to the given topic.
    pub async fn range_remaining_publish(&self, topic: String, range_remaining: RangeRemaining) {
        if let Some(publisher) = self.range_remaining_map.get(&topic) {
            Self::publish_locked(publisher.clone(), range_remaining).await;
        } else {
            // Also check using the descriptor name in case it's passed differently
            let default_topic =
                get_topic_name(PublisherDescriptors::<RangeRemaining>::RANGE_REMAINING);
            if let Some(publisher) = self.range_remaining_map.get(&default_topic) {
                Self::publish_locked(publisher.clone(), range_remaining).await;
            } else {
                log::warn!("No EV status publisher found for topic: {}", topic);
            }
        }
    }

    #[instrument(skip_all)]
    async fn publish_locked<T: protobuf::Message>(publisher: Arc<Mutex<Publisher<T>>>, message: T) {
        let publisher = publisher.lock().await;
        publisher.publish(&message).expect("Cannot publish message");
    }
}

// Register the new service bundle.
sdv::lifecycle::register_service_bundle!(AsyncServiceBundle<HarSdvVehicleDataPublisher>);

impl HarTracing for HarSdvVehicleDataPublisher {}

#[async_trait]
impl AsyncServiceBundleLauncher for HarSdvVehicleDataPublisher {
    fn new(comms: Arc<dyn Communicate>) -> Self {
        HarSdvVehicleDataPublisher { comms }
    }

    async fn launch(self, cancellation_token: CancellationToken) -> Result<(), SdvStatus> {
        let _ = self.init_har_tracing();
        info!("HAR-SDV Vehicle data publisher starting.");

        let mut telltale_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::OIL_PRESSURE,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::ENGINE_TEMP,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::CHECK_ENGINE,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::CHARGING_FAILURE,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::SEATBELT_DRIVER,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::SEATBELT_PASSENGER,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::LOW_TIRE_PRESSURE,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::AIRBAG,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::ABS,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::BRAKE,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::TRACTION,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::FOG_LIGHTS,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::PARK_LIGHTS,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::HIBEAM,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::LOWBEAM,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::TURN_SIGNAL_LEFT,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::TURN_SIGNAL_RIGHT,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::ADAS,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::MAX_SPEED_DISPLAYED,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::SPEED_LIMIT_DISPLAYED,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::EMERGENCY_LIGHT,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::OPEN_DOORS,
        )
        .await?;
        Self::map_publisher(
            &mut telltale_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TellTaleStatus>::OPEN_TRUNK,
        )
        .await?;

        let mut speed_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut speed_map,
            self.comms.as_ref(),
            PublisherDescriptors::<VehicleSpeed>::VEHICLE_SPEED,
        )
        .await?;
        Self::map_publisher(
            &mut speed_map,
            self.comms.as_ref(),
            PublisherDescriptors::<VehicleSpeed>::MAX_SPEED,
        )
        .await?;
        Self::map_publisher(
            &mut speed_map,
            self.comms.as_ref(),
            PublisherDescriptors::<VehicleSpeed>::SPEEDLIMIT,
        )
        .await?;

        let mut tire_pressure_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut tire_pressure_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TirePressure>::FRONT_LEFT,
        )
        .await?;
        Self::map_publisher(
            &mut tire_pressure_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TirePressure>::FRONT_RIGHT,
        )
        .await?;
        Self::map_publisher(
            &mut tire_pressure_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TirePressure>::REAR_LEFT,
        )
        .await?;
        Self::map_publisher(
            &mut tire_pressure_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TirePressure>::REAR_RIGHT,
        )
        .await?;
        Self::map_publisher(
            &mut tire_pressure_map,
            self.comms.as_ref(),
            PublisherDescriptors::<TirePressure>::FIFTH_WHEEL,
        )
        .await?;

        let mut gear_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut gear_map,
            self.comms.as_ref(),
            PublisherDescriptors::<CurrentGear>::CURRENT_GEAR,
        )
        .await?;

        let mut engine_rpm_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut engine_rpm_map,
            self.comms.as_ref(),
            PublisherDescriptors::<EngineRpm>::ENGINE_RPM,
        )
        .await?;

        let mut range_remaining_map = std::collections::HashMap::new();
        Self::map_publisher(
            &mut range_remaining_map,
            self.comms.as_ref(),
            PublisherDescriptors::<RangeRemaining>::RANGE_REMAINING,
        )
        .await?;

        let publishers = HarryVehicleDataPublishers {
            telltale_map,
            speed_map,
            tire_pressure_map,
            gear_map,
            engine_rpm_map,
            range_remaining_map,
        };

        info!("HAR-SDV Vehicle data publisher GRPC server is starting.");
        let mut grpc_server = create_grpc_server(GRPC_ADDRESS.to_string(), publishers);
        let _grpc_server = grpc_server.start();
        info!("GRPC Server started.");
        // waiting for cancellation
        cancellation_token.cancelled().await;
        grpc_server.shutdown();
        info!("HAR-SDV Vehicle data publisher completed.");
        Ok(())
    }
}

impl HarSdvVehicleDataPublisher {
    async fn map_publisher<Proto: protobuf::Message>(
        map: &mut std::collections::HashMap<String, Arc<Mutex<Publisher<Proto>>>>,
        comms: &dyn Communicate,
        descriptor: &sdv::mw::clientlib::pubsub_descriptor::PublisherDescriptor<Proto>,
    ) -> Result<(), SdvStatus> {
        let name = get_topic_name(descriptor);
        let publisher =
            sdv::mw::clientlib::create_publisher(comms, descriptor).await.map_err(|e| {
                log::error!("Failed to create publisher for {}: {:?}", name, e);
                e
            })?;
        map.insert(name, Arc::new(Mutex::new(publisher)));
        Ok(())
    }
}

/// Creates the GRPC server for receiving vehicle data send request.
/// This simulates receiving data from the vehicle hardware.
/// * `server_address`: The server address.
/// * `sdv_service`: To SDV service to use.
/// * returns the server
#[instrument(skip_all)]
fn create_grpc_server(server_address: String, sdv_service: HarryVehicleDataPublishers) -> Server {
    let env = Arc::new(EnvBuilder::new().build());

    // Create server
    let quota = ResourceQuota::new(Some("VehicleDataPublisherService")).resize_memory(1024 * 1024);
    let server_ch_builder = ChannelBuilder::new(env.clone()).set_resource_quota(quota);

    let service = create_sdv_vehicle_data_grpc(VehicleDataGrpcServer::new(sdv_service));
    let mut server = ServerBuilder::new(env.clone())
        .register_service(service)
        .channel_args(server_ch_builder.build_args())
        .build()
        .unwrap();
    server.add_listening_port(server_address.as_str(), ServerCredentials::insecure()).unwrap();
    server
}
