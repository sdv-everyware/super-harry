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

//! An RPC client for harry app

use clap::{ArgAction, Parser, Subcommand};
use harry_control_api::{
    driver_ui::{
        ChangeContainerConfigurationRequest, ChangeVariantRequest, DesignTokenUpdateRequest,
        DocumentSwitchedRequest, DocumentUpdatedRequest, HeartbeatRequest, HeartbeatSource,
        LocaleUpdateRequest,
    },
    vehicle_data::{
        CurrentGear, EngineRpm, Gear, Location, PublishCurrentGear, PublishEngineRpm,
        PublishTelltaleStatus, PublishTirePressure, PublishVehicleDataRequest, PublishVehicleSpeed,
        TellTaleStatus, Telltale, TirePressure, VehicleSpeed,
    },
    DriverUiCallback, VehicleDataCallback,
};

#[cfg(soong)]
use harry_control_api::{debug::MoveBuggyRequest, DebugCallback};
use std::fs;

#[derive(Parser)]
struct Cli {
    #[clap(short, long, default_value = "127.0.0.1:50051")]
    address: String,

    #[clap(long, default_value_t = false)]
    sdv: bool,

    #[clap(long)]
    fqin: Option<String>,

    #[clap(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Publishes the vehicle speed.
    Speed {
        /// The speed in km/h.
        speed: f32,
    },
    /// Publishes the current gear.
    Gear {
        /// The current gear (P, R, N, D).
        gear: String,
    },
    /// Publishes the telltale status.
    Telltale {
        /// The telltale name.
        telltale: String,
        /// Whether the telltale is active.

        #[arg(value_parser = clap::value_parser!(bool), action = ArgAction::Set, required = true)]
        alert: bool,
    },
    /// Publishes the tire pressure.
    TirePressure {
        /// The location of the tire (FrontLeft, FrontRight, RearLeft, RearRight, FifthWheel).
        location: String,
        /// The pressure in kPa.
        pressure: u32,
    },
    /// Publishes the engine RPM.
    EngineRpm {
        /// The engine RPM.
        rpm: u32,
    },
    /// Sends a heartbeat.
    Heartbeat {
        /// The uptime in milliseconds.
        uptime: u64,
    },
    /// Switches the document.
    DocumentSwitched {
        /// The ID of the document to switch to.
        document_id: String,
    },
    /// Updates the document.
    DocumentUpdated {
        /// The ID of the document to update.
        document_id: String,
        /// The path to the serialized document.
        path: String,
    },
    /// Updates the design tokens.
    DesignTokenUpdate {
        /// The theme name.
        theme: String,
        /// The variable mode.
        variable_mode: String,
    },
    /// Updates the locale.
    LocaleUpdate {
        /// The language tag.
        language_tag: String,
    },
    /// Changes a variant.
    ChangeVariant {
        /// The node ID.
        node_id: String,
        /// The variant spec.
        variant_spec: String,
    },
    /// Changes the container configuration.
    ChangeContainerConfiguration {
        /// The display ID.
        display_id: u32,
        /// The width.
        width: u32,
        /// The height.
        height: u32,
        /// The DPI.
        dpi: u32,
    },

    #[cfg(soong)]
    /// Moves the buggy.
    MoveBuggy {
        /// Optional x coordinate.
        #[arg(short, long)]
        x: Option<f32>,
        /// Optional y coordinate.
        #[arg(short, long)]
        y: Option<f32>,
        /// Optional telltale name to move buggy to.
        #[arg(short, long)]
        name: Option<String>,
    },
}

enum ClientMode {
    #[cfg(soong)]
    Sdv(Box<har_sdv_vehicledata_client::SdvVehicleDataClient>),
    #[cfg(soong)]
    Grpc(harry_grpcio_client::combined_client::CombinedClient),
    #[cfg(not(soong))]
    Grpc(harry_tonic_server::client::combined_client::CombinedClient),
}

impl VehicleDataCallback for ClientMode {
    fn publish_vehicle_data(&self, request: PublishVehicleDataRequest) -> Result<(), String> {
        match self {
            #[cfg(soong)]
            ClientMode::Sdv(c) => c.publish_vehicle_data(request),
            ClientMode::Grpc(c) => c.publish_vehicle_data(request),
        }
    }
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    #[cfg(soong)]
    let client_mode = if cli.sdv {
        let sdv_client =
            har_sdv_vehicledata_client::SdvVehicleDataClient::connect(cli.fqin.as_deref())
                .await
                .expect("Cannot connect to SDV");
        ClientMode::Sdv(Box::new(sdv_client))
    } else {
        let client =
            harry_grpcio_client::combined_client::CombinedClient::connect(cli.address.as_str());
        ClientMode::Grpc(client)
    };

    #[cfg(not(soong))]
    let client_mode = {
        if cli.sdv {
            return Err("--sdv flag is only supported when built with Soong".into());
        }
        let client = harry_tonic_server::client::combined_client::CombinedClient::connect(format!(
            "http://{}",
            cli.address
        ))
        .await
        .expect("Cannot create grpc client");
        ClientMode::Grpc(client)
    };

    match cli.command {
        Commands::Speed { speed } => {
            let request = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed { precise_speed: speed, speed: speed.round() as u32 },
            });
            client_mode.publish_vehicle_data(request)?;
        }
        Commands::Gear { gear } => {
            let gear = match gear.to_uppercase().as_str() {
                "P" | "PARK" => Gear::P,
                "R" | "REVERSE" => Gear::R,
                "N" | "NEUTRAL" => Gear::N,
                "D" | "DRIVE" => Gear::D,
                _ => {
                    return Err(format!("Invalid gear: {gear}").into());
                }
            };
            let request = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                topic: harry_control_api::vehicle_data::CurrentGearTopic::Gear,
                gear: CurrentGear { gear },
            });
            client_mode.publish_vehicle_data(request)?;
        }
        Commands::Telltale { telltale, alert } => {
            let topic = match telltale.to_lowercase().replace("_", "").replace("-", "").as_str() {
                "oilpressure" => Telltale::OilPressure,
                "enginetemp" => Telltale::EngineTemp,
                "checkengine" => Telltale::CheckEngine,
                "chargingfailure" => Telltale::ChargingFailure,
                "seatbeltdriver" => Telltale::SeatbeltDriver,
                "seatbeltpassenger" => Telltale::SeatbeltPassenger,
                "lowtirepressure" => Telltale::LowTirePressure,
                "airbag" => Telltale::Airbag,
                "abs" => Telltale::Abs,
                "brake" => Telltale::Brake,
                "traction" => Telltale::Traction,
                "foglights" => Telltale::FogLights,
                "parklights" => Telltale::ParkLights,
                "hibeam" => Telltale::Hibeam,
                "lowbeam" => Telltale::Lowbeam,
                "turnsignalleft" => Telltale::TurnSignalLeft,
                "turnsignalright" => Telltale::TurnSignalRight,
                "adas" => Telltale::Adas,
                "maxspeeddisplayed" => Telltale::MaxSpeedDisplayed,
                "speedlimitdisplayed" => Telltale::SpeedLimitDisplayed,
                "emergencylight" => Telltale::EmergencyLight,
                _ => {
                    return Err(format!("Invalid telltale: {telltale}").into());
                }
            };
            let request = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                topic,
                status: TellTaleStatus { alert },
            });
            client_mode.publish_vehicle_data(request)?;
        }
        Commands::TirePressure { location, pressure } => {
            let topic = match location.to_lowercase().replace("_", "").replace("-", "").as_str() {
                "frontleft" => Location::FrontLeft,
                "frontright" => Location::FrontRight,
                "rearleft" => Location::RearLeft,
                "rearright" => Location::RearRight,
                "fifthwheel" => Location::FifthWheel,
                _ => {
                    return Err(format!("Invalid location: {location}").into());
                }
            };
            let request = PublishVehicleDataRequest::TirePressure(PublishTirePressure {
                topic,
                pressure: TirePressure { pressure },
            });
            client_mode.publish_vehicle_data(request)?;
        }
        Commands::EngineRpm { rpm } => {
            let request = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                topic: harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm,
                rpm: EngineRpm { rpm },
            });
            client_mode.publish_vehicle_data(request)?;
        }
        Commands::Heartbeat { uptime } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("Heartbeat is currently not implemented for --sdv".into());
                }
            };
            let request = HeartbeatRequest { uptime, source: HeartbeatSource::SourceUnknown };
            client.heartbeat(request)?;
        }
        Commands::DocumentSwitched { document_id } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("DocumentSwitched is currently not implemented for --sdv".into());
                }
            };
            let request = DocumentSwitchedRequest { document_id };
            client.document_switched(request)?;
        }
        Commands::DocumentUpdated { document_id, path } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("DocumentUpdated is currently not implemented for --sdv".into());
                }
            };
            let serialized_document = fs::read(path)?;
            let request = DocumentUpdatedRequest { document_id, serialized_document };
            client.document_updated(request)?;
        }
        Commands::DesignTokenUpdate { theme, variable_mode } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("DesignTokenUpdate is currently not implemented for --sdv".into());
                }
            };
            let request =
                DesignTokenUpdateRequest { theme, variable_mode, color_tokens: Default::default() };
            client.design_token_update(request)?;
        }
        Commands::LocaleUpdate { language_tag } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("LocaleUpdate is currently not implemented for --sdv".into());
                }
            };
            let request = LocaleUpdateRequest { language_tag };
            client.locale_update(request)?;
        }
        Commands::ChangeVariant { node_id, variant_spec } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("ChangeVariant is currently not implemented for --sdv".into());
                }
            };
            let request = ChangeVariantRequest { node_id, variant_spec, animation_name: None };
            client.change_variant(request)?;
        }
        Commands::ChangeContainerConfiguration { display_id, width, height, dpi } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err(
                        "ChangeContainerConfiguration is currently not implemented for --sdv"
                            .into(),
                    );
                }
            };
            let request = ChangeContainerConfigurationRequest { display_id, width, height, dpi };
            client.change_container_configuration(request)?;
        }
        #[cfg(soong)]
        Commands::MoveBuggy { x, y, name } => {
            let client = match &client_mode {
                ClientMode::Grpc(c) => c,
                #[cfg(soong)]
                ClientMode::Sdv(_) => {
                    // TODO: Implement DriverUiCallback and DebugCallback over SDV
                    return Err("MoveBuggy is currently not implemented for --sdv".into());
                }
            };
            let request =
                MoveBuggyRequest { x: x.unwrap_or(0.0), y: y.unwrap_or(0.0), telltale_name: name };
            client.move_buggy(request)?;
        }
    }

    println!("Successfully sent request.");

    Ok(())
}
