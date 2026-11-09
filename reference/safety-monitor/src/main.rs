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

//! A monitor for display safety configurations.

mod shared;
mod telltale_monitoring;
mod vehicle_data_server;
use clap::Parser;
use harry_control_api::debug::{DebugStatus, SetDebugOutlinesRequest, TelltaleDebugStatus};
use harry_control_api::vehicle_data::Telltale;
use harry_control_api::DebugCallback;
use harry_grpcio_client::combined_client::CombinedClient;
use rustutils::android::system_properties;
use shared::{TelltaleState, TelltaleStatus};
use std::net::SocketAddr;
use std::path::PathBuf;
use std::str::FromStr;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use telltale_monitoring::{load_data_json, start_telltale_monitoring_thread};
use vehicle_data_server::VehicleDataServer;

/// Default path for telltale artifacts
pub const ARTIFACTS_PATH: &str =
    "/data/vendor/com.google.display_safety.har/assets/common/artifacts/display-1/";

/// System property for the safety monitor IP.
pub const PRODUCT_HAR_SAFETY_MONITOR_IP: &str = "persist.product.harplatform.safetymonitor";

#[derive(Parser, Debug)]
#[clap(about = "A monitor for display safety configurations.", long_about = None)]
struct Args {
    /// Path to the data.json file
    #[clap(long, default_value = format!("{}/data.json", ARTIFACTS_PATH) )]
    data_json_path: PathBuf,

    /// Path to the output directory for artifacts
    #[clap(long, default_value = ARTIFACTS_PATH)]
    artifact_base_path: PathBuf,

    /// Specific ROIs to monitor in x,y,w,h format (e.g., --rois 100,200,50,50 300,400,60,60).
    /// If not provided, ROIs are calculated from static_ui_elements in data.json.
    #[clap(long, value_parser = parse_roi, num_args = 1..)]
    rois: Option<Vec<har_screencap::Rect>>,

    /// The TFLite delegate to use for inference (cpu, gpu, nnapi).
    #[cfg(tflite)]
    #[clap(long, default_value = "cpu")]
    tflite_delegate: String,

    /// Force BGRA pixel format for TFLite inference.
    #[clap(long)]
    bgra: bool,

    /// The address of the Harry gRPC server.
    #[clap(long, default_value = "127.0.0.1:50051")]
    harry_address: String,
}

#[cfg(tflite)]
fn parse_delegate(s: &str) -> tflite_wrapper_rust::TfliteDelegate {
    match s.to_lowercase().as_str() {
        "gpu" => tflite_wrapper_rust::TfliteDelegate::Gpu,
        "nnapi" => tflite_wrapper_rust::TfliteDelegate::Nnapi,
        _ => tflite_wrapper_rust::TfliteDelegate::Cpu,
    }
}

fn parse_roi(s: &str) -> Result<har_screencap::Rect, String> {
    let parts: Vec<&str> = s.split(',').collect();
    if parts.len() != 4 {
        return Err(format!("Invalid ROI format: {}. Expected x,y,w,h", s));
    }
    let x = parts[0].parse::<u32>().map_err(|e| e.to_string())?;
    let y = parts[1].parse::<u32>().map_err(|e| e.to_string())?;
    let width = parts[2].parse::<u32>().map_err(|e| e.to_string())?;
    let height = parts[3].parse::<u32>().map_err(|e| e.to_string())?;
    Ok(har_screencap::Rect { x, y, width, height })
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    #[cfg(soong)]
    sdv_tracing::init_tracing();
    har_log::init_logger("har-safety-monitor");
    log::info!("Starting the Safety Monitor (v1.2-CV-Integrated)");
    let args = Args::parse();
    let data_json_path = args.data_json_path;
    let artifact_base_path = args.artifact_base_path;

    let data_json = load_data_json(&data_json_path)?;

    // Tracks the states of telltale data from vehicle data and buffer monitoring.
    let telltale_vehicle_data_state = Arc::new(Mutex::new(TelltaleState::new()));

    // Initialize structure that holds visibility state based on static_ui_elements
    for element in &data_json.static_ui_elements {
        telltale_vehicle_data_state.lock().unwrap().add(element.name.clone(), false);
    }

    let (data_tx, data_rx) = mpsc::channel::<TelltaleStatus>();

    // Initialize the vehicle data thread.
    let sm_ip = match system_properties::read(PRODUCT_HAR_SAFETY_MONITOR_IP) {
        Ok(Some(ip)) => {
            log::info!("Safety Monitor IP set by property '{}'.", PRODUCT_HAR_SAFETY_MONITOR_IP);
            ip
        }
        Ok(None) => {
            log::error!(
                "Safety Monitor IP is not set by property '{}'. Aborting.",
                PRODUCT_HAR_SAFETY_MONITOR_IP
            );
            std::process::exit(1);
        }
        Err(e) => {
            log::error!(
                "Could not fetch Safety Monitor IP property '{}': {:?}",
                PRODUCT_HAR_SAFETY_MONITOR_IP,
                e
            );
            std::process::exit(1);
        }
    };
    let server_addr = SocketAddr::from_str(&format!("{sm_ip}:50052"))?;

    let sm_server = VehicleDataServer::new();
    let mut sm_server_token = sm_server.start(vec![server_addr], data_tx)?;
    log::info!("Vehicle data server started on {server_addr}");

    let telltale_state_clone = telltale_vehicle_data_state.clone();

    // Initialize the thread the fetches the buffer and runs pixel tests.
    let _ = thread::spawn(move || {
        log::info!("Telltale receiver thread started");

        // The seatbelt telltale is a combination of the passenger and driver
        // seatbelt vehicle signals.
        let mut seatbelt_state = std::collections::HashMap::from([
            (Telltale::SeatbeltDriver, false),
            (Telltale::SeatbeltPassenger, false),
        ]);

        for telltale_status in data_rx {
            let telltale_name = match telltale_status.topic {
                Telltale::Abs => "telltale/abs",
                Telltale::Airbag => "telltale/airbag",
                Telltale::Brake => "telltale/brake",
                Telltale::FogLights => "telltale/fog-lights",
                Telltale::Hibeam => "telltale/hi-beam",
                Telltale::Lowbeam => "telltale/low-beam",
                Telltale::LowTirePressure => "telltale/low-tire-pressure",
                Telltale::SeatbeltDriver | Telltale::SeatbeltPassenger => "telltale/no-seatbelt",
                Telltale::ParkLights => "telltale/park-lights",
                Telltale::Traction => "telltale/traction",
                _ => "unknown",
            };

            if telltale_name == "telltale/no-seatbelt" {
                seatbelt_state.insert(telltale_status.topic, telltale_status.visibility);
                let is_seatbelt_visible =
                    *seatbelt_state.get(&Telltale::SeatbeltDriver).unwrap_or(&false)
                        || *seatbelt_state.get(&Telltale::SeatbeltPassenger).unwrap_or(&false);

                telltale_state_clone
                    .lock()
                    .unwrap()
                    .set_value(telltale_name.to_string(), is_seatbelt_visible);
                log::info!("Updated {:#?} to {:#?}", telltale_name, is_seatbelt_visible);
            } else if telltale_name != "unknown" {
                telltale_state_clone
                    .lock()
                    .unwrap()
                    .set_value(telltale_name.to_string(), telltale_status.visibility);
                log::info!("Updated {:#?} to {:#?}", telltale_name, telltale_status.visibility);
            } else {
                log::warn!("Received unknown telltale topic: {:?}", telltale_status.topic);
            }
        }

        log::error!("Vehicle data channel disconnected");
        if let Ok(status) = sm_server_token.check_status() {
            log::error!("Server status: {:?}", status);
        } else {
            log::error!("Failed to get server status");
        }
    });

    let (buffer_tx, buffer_rx) = mpsc::channel::<TelltaleState>();

    start_telltale_monitoring_thread(
        data_json_path,
        artifact_base_path,
        args.rois,
        #[cfg(tflite)]
        parse_delegate(&args.tflite_delegate),
        args.bgra,
        buffer_tx,
    );

    // Initialize Harry gRPC client.
    let harry_client = CombinedClient::connect(&args.harry_address);
    log::info!("Connected to Harry gRPC server at {}", args.harry_address);

    let mut mismatch_trackers: std::collections::HashMap<String, Instant> =
        std::collections::HashMap::new();

    let mut previous_debug_statuses: Vec<TelltaleDebugStatus> = Vec::new();

    // Check flags for a mismatch between what is on screen and what is expected.
    loop {
        let _span = tracing::info_span!("mismatch_check_loop").entered();

        // Block until we get at least one update from the monitoring thread.
        // This synchronizes the check loop with the monitoring frequency.
        let mut latest_buffer_states = match buffer_rx.recv() {
            Ok(states) => states,
            Err(mpsc::RecvError) => {
                log::error!("Connection with buffer status thread failed.");
                return Ok(());
            }
        };

        // Drain any additional pending updates to ensure we're using the absolute latest data.
        while let Ok(states) = buffer_rx.try_recv() {
            latest_buffer_states = states;
        }

        let mut debug_statuses = Vec::new();

        for (name, visibility) in latest_buffer_states {
            let should_be_visible = telltale_vehicle_data_state.lock().unwrap().get_value(&name);

            let status = if visibility && should_be_visible {
                DebugStatus::Match
            } else if visibility && !should_be_visible {
                DebugStatus::FalsePositive
            } else if !visibility && should_be_visible {
                DebugStatus::Missing
            } else {
                DebugStatus::Normal
            };

            // Map name to node_id by adding '#' prefix if needed.
            let node_id = if name.starts_with('#') { name.clone() } else { format!("#{}", name) };

            debug_statuses.push(TelltaleDebugStatus { node_id, status });

            if visibility != should_be_visible {
                let first_mismatch =
                    mismatch_trackers.entry(name.clone()).or_insert_with(Instant::now);
                if first_mismatch.elapsed() > Duration::from_millis(shared::MONITOR_HOLD_TIME_MS) {
                    log::error!(
                        "Telltale Mismatch for {:#?}: On Screen: {:#?} - Vehicle Data: {:#?}",
                        name,
                        visibility,
                        should_be_visible
                    );
                }
            } else {
                mismatch_trackers.remove(&name);
                if visibility && should_be_visible {
                    log::info!("Telltale {:#?} is correctly visible.", name);
                }
            }
        }

        // Only send debug outlines if they have changed.
        if debug_statuses != previous_debug_statuses {
            // Send debug outlines to Harry.
            if let Err(e) = harry_client
                .set_debug_outlines(SetDebugOutlinesRequest { statuses: debug_statuses.clone() })
            {
                log::warn!("Failed to set debug outlines on Harry: {}", e);
            }
            previous_debug_statuses = debug_statuses;
        }
    }
}
