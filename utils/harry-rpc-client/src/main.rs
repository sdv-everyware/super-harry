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
    debug::MoveBuggyRequest,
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
    DebugCallback, DriverUiCallback, VehicleDataCallback,
};
use std::fs;

#[derive(Parser)]
struct Cli {
    #[clap(short, long, default_value = "127.0.0.1:50051")]
    address: String,

    #[clap(subcommand)]
    command: Commands,
}

#[derive(Subcommand)]
enum Commands {
    /// Publishes the vehicle speed.
    Speed {
        /// The speed in km/h.
        speed: u32,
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
        /// The x coordinate.
        x: String,
        /// The y coordinate.
        y: String,
    },
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let cli = Cli::parse();

    // Instantiate a platform-specific implementation
    #[cfg(not(soong))]
    let client = harry_tonic_server::client::combined_client::CombinedClient::connect(format!(
        "http://{}",
        cli.address
    ))
    .await
    .expect("Cannot create grpc client");
    #[cfg(soong)]
    let client =
        harry_grpcio_client::combined_client::CombinedClient::connect(cli.address.as_str());

    match cli.command {
        Commands::Speed { speed } => {
            let request = PublishVehicleDataRequest::VehicleSpeed(PublishVehicleSpeed {
                topic: harry_control_api::vehicle_data::VehicleSpeedTopic::VehicleSpeed,
                speed: VehicleSpeed { precise_speed: speed as f32, speed },
            });
            client.publish_vehicle_data(request)?;
        }
        Commands::Gear { gear } => {
            let gear = match gear.to_uppercase().as_str() {
                "P" => Gear::P,
                "R" => Gear::R,
                "N" => Gear::N,
                "D" => Gear::D,
                _ => {
                    return Err(format!("Invalid gear: {gear}").into());
                }
            };
            let request = PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                topic: harry_control_api::vehicle_data::CurrentGearTopic::Gear,
                gear: CurrentGear { gear },
            });
            client.publish_vehicle_data(request)?;
        }
        Commands::Telltale { telltale, alert } => {
            let topic = match telltale.as_str() {
                "OilPressure" => Telltale::OilPressure,
                "EngineTemp" => Telltale::EngineTemp,
                "CheckEngine" => Telltale::CheckEngine,
                "ChargingFailure" => Telltale::ChargingFailure,
                "SeatbeltDriver" => Telltale::SeatbeltDriver,
                "SeatbeltPassenger" => Telltale::SeatbeltPassenger,
                "LowTirePressure" => Telltale::LowTirePressure,
                "Airbag" => Telltale::Airbag,
                "Abs" => Telltale::Abs,
                "Brake" => Telltale::Brake,
                "Traction" => Telltale::Traction,
                "FogLights" => Telltale::FogLights,
                "ParkLights" => Telltale::ParkLights,
                "Hibeam" => Telltale::Hibeam,
                "Lowbeam" => Telltale::Lowbeam,
                "TurnSignalLeft" => Telltale::TurnSignalLeft,
                "TurnSignalRight" => Telltale::TurnSignalRight,
                "Adas" => Telltale::Adas,
                "MaxSpeedDisplayed" => Telltale::MaxSpeedDisplayed,
                "SpeedLimitDisplayed" => Telltale::SpeedLimitDisplayed,
                "EmergencyLight" => Telltale::EmergencyLight,
                _ => {
                    return Err(format!("Invalid telltale: {telltale}").into());
                }
            };
            let request = PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                topic,
                status: TellTaleStatus { alert },
            });
            client.publish_vehicle_data(request)?;
        }
        Commands::TirePressure { location, pressure } => {
            let topic = match location.as_str() {
                "FrontLeft" => Location::FrontLeft,
                "FrontRight" => Location::FrontRight,
                "RearLeft" => Location::RearLeft,
                "RearRight" => Location::RearRight,
                "FifthWheel" => Location::FifthWheel,
                _ => {
                    return Err(format!("Invalid location: {location}").into());
                }
            };
            let request = PublishVehicleDataRequest::TirePressure(PublishTirePressure {
                topic,
                pressure: TirePressure { pressure },
            });
            client.publish_vehicle_data(request)?;
        }
        Commands::EngineRpm { rpm } => {
            let request = PublishVehicleDataRequest::EngineRpm(PublishEngineRpm {
                topic: harry_control_api::vehicle_data::EngineRpmTopic::EngineRpm,
                rpm: EngineRpm { rpm },
            });
            client.publish_vehicle_data(request)?;
        }
        Commands::Heartbeat { uptime } => {
            let request = HeartbeatRequest { uptime, source: HeartbeatSource::SourceUnknown };
            client.heartbeat(request)?;
        }
        Commands::DocumentSwitched { document_id } => {
            let request = DocumentSwitchedRequest { document_id };
            client.document_switched(request)?;
        }
        Commands::DocumentUpdated { document_id, path } => {
            let serialized_document = fs::read(path)?;
            let request = DocumentUpdatedRequest { document_id, serialized_document };
            client.document_updated(request)?;
        }
        Commands::DesignTokenUpdate { theme, variable_mode } => {
            let request = DesignTokenUpdateRequest { theme, variable_mode };
            client.design_token_update(request)?;
        }
        Commands::LocaleUpdate { language_tag } => {
            let request = LocaleUpdateRequest { language_tag };
            client.locale_update(request)?;
        }
        Commands::ChangeVariant { node_id, variant_spec } => {
            let request = ChangeVariantRequest { node_id, variant_spec };
            client.change_variant(request)?;
        }
        Commands::ChangeContainerConfiguration { display_id, width, height, dpi } => {
            let request = ChangeContainerConfigurationRequest { display_id, width, height, dpi };
            client.change_container_configuration(request)?;
        }
        #[cfg(soong)]
        Commands::MoveBuggy { x, y } => {
            let x = x.parse::<f32>().map_err(|e| format!("Invalid x coordinate: {e}"))?;
            let y = y.parse::<f32>().map_err(|e| format!("Invalid y coordinate: {e}"))?;
            let request = MoveBuggyRequest { x, y };
            client.move_buggy(request)?;
        }
    }

    println!("Successfully sent request.");

    Ok(())
}
