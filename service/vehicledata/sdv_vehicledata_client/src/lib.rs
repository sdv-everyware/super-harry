// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//     http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

//! SDV client library for publishing vehicle telemetry using harry-control-api.

use std::collections::HashMap;
use std::str::FromStr;

use anyhow::Context;
use harry_control_api::vehicle_data::{
    Gear as ControlGear, Location as ControlLocation, PublishVehicleDataRequest,
    Telltale as ControlTelltale, VehicleSpeedTopic as ControlSpeedTopic,
};
use harry_control_api::VehicleDataCallback;
use log::{info, warn};
use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::{
    CurrentGear, EngineRpm, Gear as CatalogGear, RangeRemaining, TellTaleStatus, VehicleSpeed,
};
use protobuf::EnumOrUnknown;
use sdv::comms::id::ServiceFqin;
use sdv::comms::ContextRef;
use sdv::mw::clientlib::{create_publisher, PublisherDescriptorFull};
use sdv::mw::{Publisher, SdvComms};

/// Default FQIN for standalone client instances when not operating as a service bundle.
pub const DEFAULT_CLIENT_FQIN: &str =
    "local-vm:com.google.sdv.display_safety.HarryRpcClient/default";

/// Client responsible for publishing vehicle telemetry to SDV SOME/IP topics.
pub struct SdvVehicleDataClient {
    speed: Publisher<VehicleSpeed>,
    max_speed: Publisher<VehicleSpeed>,
    speedlimit: Publisher<VehicleSpeed>,
    rpm: Publisher<EngineRpm>,
    gear: Publisher<CurrentGear>,
    telltales: HashMap<String, Publisher<TellTaleStatus>>,
    tires: HashMap<String, Publisher<TirePressure>>,
    range_remaining: Publisher<RangeRemaining>,
}

impl SdvVehicleDataClient {
    /// Creates a new client using an existing SDV Comms instance.
    pub async fn from_comms(mw_comms: &SdvComms) -> anyhow::Result<Self> {
        let speed = create_publisher(
            mw_comms,
            &PublisherDescriptorFull::<VehicleSpeed>::new("vehicle-speed"),
        )
        .await?;
        let max_speed =
            create_publisher(mw_comms, &PublisherDescriptorFull::<VehicleSpeed>::new("max-speed"))
                .await?;
        let speedlimit =
            create_publisher(mw_comms, &PublisherDescriptorFull::<VehicleSpeed>::new("speedlimit"))
                .await?;
        let rpm =
            create_publisher(mw_comms, &PublisherDescriptorFull::<EngineRpm>::new("engine-rpm"))
                .await?;
        let gear = create_publisher(
            mw_comms,
            &PublisherDescriptorFull::<CurrentGear>::new("current-gear"),
        )
        .await?;

        let telltale_topics = [
            "oil-pressure",
            "engine-temp",
            "check-engine",
            "charging-failure",
            "seatbelt-driver",
            "seatbelt-passenger",
            "low-tire-pressure",
            "airbag",
            "abs",
            "brake",
            "traction",
            "fog-lights",
            "park-lights",
            "hibeam",
            "lowbeam",
            "turn-signal-left",
            "turn-signal-right",
            "adas",
            "max-speed-displayed",
            "speed-limit-displayed",
            "emergency-light",
            "open-doors",
            "open-trunk",
        ];
        let mut telltales = HashMap::new();
        for topic in telltale_topics {
            let publ =
                create_publisher(mw_comms, &PublisherDescriptorFull::<TellTaleStatus>::new(topic))
                    .await?;
            telltales.insert(topic.to_string(), publ);
        }

        let tire_topics = ["front-left", "front-right", "rear-left", "rear-right", "fifth-wheel"];
        let mut tires = HashMap::new();
        for topic in tire_topics {
            let publ =
                create_publisher(mw_comms, &PublisherDescriptorFull::<TirePressure>::new(topic))
                    .await?;
            tires.insert(topic.to_string(), publ);
        }

        let range_remaining = create_publisher(
            mw_comms,
            &PublisherDescriptorFull::<RangeRemaining>::new("range-remaining"),
        )
        .await?;

        Ok(Self { speed, max_speed, speedlimit, rpm, gear, telltales, tires, range_remaining })
    }

    /// Connects to SDV Comms and initializes the client.
    ///
    /// If `fqin` is None, uses `DEFAULT_CLIENT_FQIN`.
    pub async fn connect(fqin: Option<&str>) -> anyhow::Result<Self> {
        let fqin_str = fqin.unwrap_or(DEFAULT_CLIENT_FQIN);
        info!("SdvVehicleDataClient connecting with FQIN: {}", fqin_str);
        let service_fqin = ServiceFqin::from_str(fqin_str).context("Failed to parse FQIN")?;
        let context = ContextRef::create(service_fqin);
        let comms = SdvComms { context };
        Self::from_comms(&comms).await
    }
}

impl VehicleDataCallback for SdvVehicleDataClient {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        match request {
            PublishVehicleDataRequest::VehicleSpeed(req) => {
                let publ = match req.topic {
                    ControlSpeedTopic::VehicleSpeed => &self.speed,
                    ControlSpeedTopic::MaxSpeed => &self.max_speed,
                    ControlSpeedTopic::Speedlimit => &self.speedlimit,
                };
                let data = VehicleSpeed {
                    speed: req.speed.speed,
                    precise_speed: req.speed.precise_speed,
                    ..Default::default()
                };
                publ.publish(&data).map_err(|e| format!("Failed to publish VehicleSpeed: {:?}", e))
            }
            PublishVehicleDataRequest::TelltaleStatus(req) => {
                let topic_str = match req.topic {
                    ControlTelltale::OilPressure => "oil-pressure",
                    ControlTelltale::EngineTemp => "engine-temp",
                    ControlTelltale::CheckEngine => "check-engine",
                    ControlTelltale::ChargingFailure => "charging-failure",
                    ControlTelltale::SeatbeltDriver => "seatbelt-driver",
                    ControlTelltale::SeatbeltPassenger => "seatbelt-passenger",
                    ControlTelltale::LowTirePressure => "low-tire-pressure",
                    ControlTelltale::Airbag => "airbag",
                    ControlTelltale::Abs => "abs",
                    ControlTelltale::Brake => "brake",
                    ControlTelltale::Traction => "traction",
                    ControlTelltale::FogLights => "fog-lights",
                    ControlTelltale::ParkLights => "park-lights",
                    ControlTelltale::Hibeam => "hibeam",
                    ControlTelltale::Lowbeam => "lowbeam",
                    ControlTelltale::TurnSignalLeft => "turn-signal-left",
                    ControlTelltale::TurnSignalRight => "turn-signal-right",
                    ControlTelltale::Adas => "adas",
                    ControlTelltale::MaxSpeedDisplayed => "max-speed-displayed",
                    ControlTelltale::SpeedLimitDisplayed => "speed-limit-displayed",
                    ControlTelltale::EmergencyLight => "emergency-light",
                    ControlTelltale::OpenDoors => "open-doors",
                    ControlTelltale::OpenTrunk => "open-trunk",
                };
                if let Some(publ) = self.telltales.get(topic_str) {
                    let data = TellTaleStatus { alert: req.status.alert, ..Default::default() };
                    publ.publish(&data)
                        .map_err(|e| format!("Failed to publish TellTaleStatus: {:?}", e))
                } else {
                    warn!("Unknown telltale topic: {}", topic_str);
                    Err(format!("Unknown telltale topic: {}", topic_str))
                }
            }
            PublishVehicleDataRequest::CurrentGear(req) => {
                let catalog_gear = match req.gear.gear {
                    ControlGear::P => CatalogGear::P,
                    ControlGear::R => CatalogGear::R,
                    ControlGear::N => CatalogGear::N,
                    ControlGear::D => CatalogGear::D,
                };
                let data =
                    CurrentGear { gear: EnumOrUnknown::new(catalog_gear), ..Default::default() };
                self.gear
                    .publish(&data)
                    .map_err(|e| format!("Failed to publish CurrentGear: {:?}", e))
            }
            PublishVehicleDataRequest::TirePressure(req) => {
                let topic_str = match req.topic {
                    ControlLocation::FrontLeft => "front-left",
                    ControlLocation::FrontRight => "front-right",
                    ControlLocation::RearLeft => "rear-left",
                    ControlLocation::RearRight => "rear-right",
                    ControlLocation::FifthWheel => "fifth-wheel",
                };
                if let Some(publ) = self.tires.get(topic_str) {
                    let data =
                        TirePressure { pressure: req.pressure.pressure, ..Default::default() };
                    publ.publish(&data)
                        .map_err(|e| format!("Failed to publish TirePressure: {:?}", e))
                } else {
                    warn!("Unknown tire location topic: {}", topic_str);
                    Err(format!("Unknown tire location topic: {}", topic_str))
                }
            }
            PublishVehicleDataRequest::EngineRpm(req) => {
                let data = EngineRpm { rpm: req.rpm.rpm, ..Default::default() };
                self.rpm.publish(&data).map_err(|e| format!("Failed to publish EngineRpm: {:?}", e))
            }
            PublishVehicleDataRequest::RangeRemaining(req) => {
                let data = RangeRemaining {
                    remaining_range: req.status.remaining_range,
                    ..Default::default()
                };
                self.range_remaining
                    .publish(&data)
                    .map_err(|e| format!("Failed to publish RangeRemaining: {:?}", e))
            }
            _ => {
                // Ignore unsupported data types for now.
                Ok(())
            }
        }
    }
}
