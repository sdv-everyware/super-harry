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

#[cfg(test)]
mod occlusion_test;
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
use std::path::{Path, PathBuf};
use std::str::FromStr;
use std::sync::{mpsc, Arc, Mutex};
use std::thread;
use std::time::{Duration, Instant};
use telltale_monitoring::{load_data_json, start_telltale_monitoring_thread};
use vehicle_data_server::VehicleDataServer;

/// Default candidate resource base directories to search if --res-base-dir is not specified.
pub const DEFAULT_RES_BASE_DIRS: &[&str] = &[
    "/data/com.google.sdv.display_safety.har/assets",
    "/apex/com.google.sdv.display_safety.har/etc/harry/assets",
    "/product/etc/harry/assets",
];

/// Relative path from a resource base directory to display-2 artifacts.
pub const DISPLAY_2_ARTIFACTS_REL_PATH: &str = "common/artifacts/display-2";

/// Base path for assets and artifacts inside the product/data partition (kept for backwards compatibility).
pub const ARTIFACTS_PATH: &str =
    "/data/com.google.sdv.display_safety.har/assets/common/artifacts/display-2/";

/// System property for the safety monitor IP.
pub const PRODUCT_HAR_SAFETY_MONITOR_IP: &str = "persist.harplatform.safetymonitor";

#[derive(Parser, Debug, PartialEq)]
#[clap(about = "A monitor for display safety configurations.", long_about = None)]
struct Args {
    /// The base directory for resources
    #[clap(short = 'r', long = "res-base-dir")]
    res_base_dir: Option<PathBuf>,

    /// Path to the data.json file
    #[clap(long)]
    data_json_path: Option<PathBuf>,

    /// Path to the output directory for artifacts
    #[clap(long)]
    artifact_base_path: Option<PathBuf>,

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

struct FadeOutTracker {
    fade_out_duration: Duration,
    last_should_be_visible_time: Option<Instant>,
}

/// Resolves the paths to data.json and the artifacts base directory.
///
/// Priority:
/// 1. If explicit --res-base-dir is provided:
///    - artifact_base_path = <res-base-dir>/common/artifacts/display-2/ (unless --artifact-base-path given)
///    - data_json_path = <artifact_base_path>/data.json (unless --data-json-path given)
/// 2. If explicit --data-json-path is provided and exists, use it.
/// 3. Otherwise, search candidate base directories (/data, /apex, /product) in order
///    and pick the first where data.json exists.
/// 4. Fallback to /data default paths if none exist yet.
pub fn resolve_resource_paths(
    res_base_dir: Option<&Path>,
    explicit_data_json_path: Option<PathBuf>,
    explicit_artifact_base_path: Option<PathBuf>,
) -> (PathBuf, PathBuf) {
    resolve_resource_paths_with_candidates(
        res_base_dir,
        explicit_data_json_path,
        explicit_artifact_base_path,
        DEFAULT_RES_BASE_DIRS,
    )
}

/// Resolves the paths to data.json and artifacts base directory with candidate base directories.
pub fn resolve_resource_paths_with_candidates(
    res_base_dir: Option<&Path>,
    explicit_data_json_path: Option<PathBuf>,
    explicit_artifact_base_path: Option<PathBuf>,
    candidate_dirs: &[&str],
) -> (PathBuf, PathBuf) {
    if let Some(base) = res_base_dir {
        let artifact_path =
            explicit_artifact_base_path.unwrap_or_else(|| base.join(DISPLAY_2_ARTIFACTS_REL_PATH));
        let data_json = explicit_data_json_path.unwrap_or_else(|| artifact_path.join("data.json"));
        return (data_json, artifact_path);
    }

    if let Some(ref data_json) = explicit_data_json_path {
        if data_json.exists() {
            let artifact_path = explicit_artifact_base_path.unwrap_or_else(|| {
                data_json
                    .parent()
                    .map(Path::to_path_buf)
                    .unwrap_or_else(|| PathBuf::from(ARTIFACTS_PATH))
            });
            return (data_json.clone(), artifact_path);
        }
    }

    for base_dir_str in candidate_dirs {
        let candidate_base = Path::new(base_dir_str);
        let candidate_artifacts = candidate_base.join(DISPLAY_2_ARTIFACTS_REL_PATH);
        let candidate_data_json = candidate_artifacts.join("data.json");
        if candidate_data_json.exists() {
            log::info!(
                "Resolved resource paths from base {:?}: data.json={:?}, artifacts={:?}",
                candidate_base,
                candidate_data_json,
                candidate_artifacts
            );
            let artifact_path = explicit_artifact_base_path.unwrap_or(candidate_artifacts);
            let data_json = explicit_data_json_path.unwrap_or(candidate_data_json);
            return (data_json, artifact_path);
        }
    }

    let default_artifacts =
        explicit_artifact_base_path.unwrap_or_else(|| PathBuf::from(ARTIFACTS_PATH));
    let default_data_json =
        explicit_data_json_path.unwrap_or_else(|| default_artifacts.join("data.json"));
    (default_data_json, default_artifacts)
}

fn main() -> Result<(), Box<dyn std::error::Error + Send + Sync>> {
    #[cfg(soong)]
    sdv_tracing::init_tracing();
    har_log::init_logger("har-safety-monitor");
    log::info!("Starting the Safety Monitor (v1.2-CV-Integrated)");
    let args = Args::parse();
    let (data_json_path, artifact_base_path) = resolve_resource_paths(
        args.res_base_dir.as_deref(),
        args.data_json_path,
        args.artifact_base_path,
    );

    let data_json = load_data_json(&data_json_path)?;

    // Tracks the states of telltale data from vehicle data and buffer monitoring.
    let telltale_vehicle_data_state = Arc::new(Mutex::new(TelltaleState::new()));

    // Initialize structure that holds visibility state based on static_ui_elements
    for element in &data_json.static_ui_elements {
        telltale_vehicle_data_state.lock().unwrap().add(element.name.clone(), false);
    }

    let mut fade_trackers = std::collections::HashMap::new();
    for element in &data_json.static_ui_elements {
        if let Some(fade_ms) = element.fade_out_ms {
            fade_trackers.insert(
                element.name.clone(),
                FadeOutTracker {
                    fade_out_duration: Duration::from_millis(fade_ms)
                        + Duration::from_millis(shared::MONITOR_HOLD_TIME_MS),
                    last_should_be_visible_time: None,
                },
            );
        }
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
    let mut sm_server_token: Box<dyn harry_control_api::server::ServiceToken> =
        sm_server.start(vec![server_addr], data_tx)?;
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
                Telltale::OpenDoors => "telltale/open-doors",
                Telltale::OpenTrunk => "telltale/open-trunk",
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

        let vehicle_state = telltale_vehicle_data_state.lock().unwrap().clone();

        for (name, visibility) in latest_buffer_states {
            let should_be_visible = vehicle_state.get_value(&name);

            // Update last should_be_visible time
            if should_be_visible {
                if let Some(tracker) = fade_trackers.get_mut(&name) {
                    tracker.last_should_be_visible_time = Some(Instant::now());
                }
            }

            // Adjust visibility checking based on fade out tracker
            let mut in_fade_out = false;
            if !should_be_visible {
                if let Some(tracker) = fade_trackers.get(&name) {
                    if let Some(last_time) = tracker.last_should_be_visible_time {
                        if last_time.elapsed() < tracker.fade_out_duration {
                            in_fade_out = true;
                        }
                    }
                }
            }

            let status = if visibility && should_be_visible {
                DebugStatus::Match
            } else if visibility && !should_be_visible {
                if in_fade_out {
                    DebugStatus::Normal
                } else {
                    DebugStatus::FalsePositive
                }
            } else if !visibility && should_be_visible {
                DebugStatus::Missing
            } else {
                DebugStatus::Normal
            };

            // Map name to node_id by adding '#' prefix if needed.
            let node_id = if name.starts_with('#') { name.clone() } else { format!("#{name}") };

            debug_statuses.push(TelltaleDebugStatus { node_id, status });

            let is_mismatch = (visibility != should_be_visible)
                && !(visibility && !should_be_visible && in_fade_out);

            if is_mismatch {
                let is_new_mismatch = !mismatch_trackers.contains_key(&name);
                let first_mismatch =
                    mismatch_trackers.entry(name.clone()).or_insert_with(Instant::now);
                if is_new_mismatch {
                    tracing::warn!(
                        "Telltale Mismatch first detected for {:#?}: On Screen: {:#?} - Vehicle Data: {:#?}",
                        name,
                        visibility,
                        should_be_visible
                    );
                }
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

#[cfg(test)]
mod resource_path_tests {
    use super::*;
    use std::fs::{create_dir_all, File};
    use tempfile::tempdir;

    #[test]
    fn test_resolve_resource_paths_with_res_base_dir() {
        let res_dir = Path::new("/custom/assets");
        let (data_json, artifacts) = resolve_resource_paths(Some(res_dir), None, None);
        assert_eq!(artifacts, PathBuf::from("/custom/assets/common/artifacts/display-2"));
        assert_eq!(data_json, PathBuf::from("/custom/assets/common/artifacts/display-2/data.json"));
    }

    #[test]
    fn test_resolve_resource_paths_with_res_base_dir_and_explicit_overrides() {
        let res_dir = Path::new("/custom/assets");
        let custom_data = PathBuf::from("/custom/other/data.json");
        let custom_artifacts = PathBuf::from("/custom/other/artifacts");

        // Overriding only data_json_path
        let (data_json, artifacts) =
            resolve_resource_paths(Some(res_dir), Some(custom_data.clone()), None);
        assert_eq!(artifacts, PathBuf::from("/custom/assets/common/artifacts/display-2"));
        assert_eq!(data_json, custom_data);

        // Overriding only artifact_base_path
        let (data_json, artifacts) =
            resolve_resource_paths(Some(res_dir), None, Some(custom_artifacts.clone()));
        assert_eq!(artifacts, custom_artifacts);
        assert_eq!(data_json, PathBuf::from("/custom/other/artifacts/data.json"));

        // Overriding both
        let (data_json, artifacts) = resolve_resource_paths(
            Some(res_dir),
            Some(custom_data.clone()),
            Some(custom_artifacts.clone()),
        );
        assert_eq!(data_json, custom_data);
        assert_eq!(artifacts, custom_artifacts);
    }

    #[test]
    fn test_resolve_resource_paths_with_explicit_existing_paths() {
        let dir = tempdir().unwrap();
        let custom_data_json = dir.path().join("my_data.json");
        File::create(&custom_data_json).unwrap();
        let custom_artifacts = dir.path().join("my_artifacts");

        // When both explicit data_json and explicit artifacts are provided and data_json exists
        let (data_json, artifacts) = resolve_resource_paths(
            None,
            Some(custom_data_json.clone()),
            Some(custom_artifacts.clone()),
        );
        assert_eq!(data_json, custom_data_json);
        assert_eq!(artifacts, custom_artifacts);

        // When only explicit data_json is provided and exists, artifact path is inferred from its parent
        let (data_json, artifacts) =
            resolve_resource_paths(None, Some(custom_data_json.clone()), None);
        assert_eq!(data_json, custom_data_json);
        assert_eq!(artifacts, dir.path().to_path_buf());
    }

    #[test]
    fn test_resolve_resource_paths_with_candidate_dirs() {
        let dir = tempdir().unwrap();
        let cand1 = dir.path().join("cand1");
        let cand2 = dir.path().join("cand2");

        let cand2_artifacts = cand2.join(DISPLAY_2_ARTIFACTS_REL_PATH);
        create_dir_all(&cand2_artifacts).unwrap();
        let cand2_data_json = cand2_artifacts.join("data.json");
        File::create(&cand2_data_json).unwrap();

        let cand1_str = cand1.to_str().unwrap();
        let cand2_str = cand2.to_str().unwrap();
        let candidate_dirs = [cand1_str, cand2_str];

        // cand1 does not have data.json, cand2 does -> picks cand2
        let (data_json, artifacts) =
            resolve_resource_paths_with_candidates(None, None, None, &candidate_dirs);
        assert_eq!(data_json, cand2_data_json);
        assert_eq!(artifacts, cand2_artifacts);

        // cand2 has data.json, but explicit artifact path override is provided
        let custom_artifacts = dir.path().join("override_artifacts");
        let (data_json, artifacts) = resolve_resource_paths_with_candidates(
            None,
            None,
            Some(custom_artifacts.clone()),
            &candidate_dirs,
        );
        assert_eq!(data_json, cand2_data_json);
        assert_eq!(artifacts, custom_artifacts);

        // cand2 has data.json, but non-existent explicit data_json override is provided
        let custom_data = dir.path().join("non_existent.json");
        let (data_json, artifacts) = resolve_resource_paths_with_candidates(
            None,
            Some(custom_data.clone()),
            None,
            &candidate_dirs,
        );
        assert_eq!(data_json, custom_data);
        assert_eq!(artifacts, cand2_artifacts);
    }

    #[test]
    fn test_resolve_resource_paths_default_fallback() {
        // No candidates match and no explicit arguments provided
        let empty_candidates: [&str; 0] = [];
        let (data_json, artifacts) =
            resolve_resource_paths_with_candidates(None, None, None, &empty_candidates);
        assert_eq!(artifacts, PathBuf::from(ARTIFACTS_PATH));
        assert_eq!(data_json, PathBuf::from(ARTIFACTS_PATH).join("data.json"));

        // Fallback with explicit artifact_base_path only
        let custom_artifacts = PathBuf::from("/fallback/artifacts");
        let (data_json, artifacts) = resolve_resource_paths_with_candidates(
            None,
            None,
            Some(custom_artifacts.clone()),
            &empty_candidates,
        );
        assert_eq!(artifacts, custom_artifacts);
        assert_eq!(data_json, PathBuf::from("/fallback/artifacts/data.json"));

        // Fallback with non-existent explicit data_json_path only
        let custom_data = PathBuf::from("/fallback/non_existent_data.json");
        let (data_json, artifacts) = resolve_resource_paths_with_candidates(
            None,
            Some(custom_data.clone()),
            None,
            &empty_candidates,
        );
        assert_eq!(artifacts, PathBuf::from(ARTIFACTS_PATH));
        assert_eq!(data_json, custom_data);
    }

    #[test]
    fn test_parse_roi_valid() {
        let roi = parse_roi("100,200,50,60").unwrap();
        assert_eq!(roi.x, 100);
        assert_eq!(roi.y, 200);
        assert_eq!(roi.width, 50);
        assert_eq!(roi.height, 60);

        let roi_zero = parse_roi("0,0,0,0").unwrap();
        assert_eq!(roi_zero.x, 0);
        assert_eq!(roi_zero.y, 0);
        assert_eq!(roi_zero.width, 0);
        assert_eq!(roi_zero.height, 0);
    }

    #[test]
    fn test_parse_roi_failures() {
        assert!(parse_roi("").is_err());
        assert!(parse_roi("100,200,50").is_err());
        assert!(parse_roi("100,200,50,60,70").is_err());
        assert!(parse_roi("abc,200,50,60").is_err());
        assert!(parse_roi("100,-20,50,60").is_err());
        assert!(parse_roi("100,200,foo,60").is_err());
        assert!(parse_roi("100,200,50,bar").is_err());
    }

    #[test]
    #[cfg(tflite)]
    fn test_parse_delegate() {
        assert!(matches!(parse_delegate("cpu"), tflite_wrapper_rust::TfliteDelegate::Cpu));
        assert!(matches!(parse_delegate("CPU"), tflite_wrapper_rust::TfliteDelegate::Cpu));
        assert!(matches!(parse_delegate("gpu"), tflite_wrapper_rust::TfliteDelegate::Gpu));
        assert!(matches!(parse_delegate("Gpu"), tflite_wrapper_rust::TfliteDelegate::Gpu));
        assert!(matches!(parse_delegate("nnapi"), tflite_wrapper_rust::TfliteDelegate::Nnapi));
        assert!(matches!(parse_delegate("NNAPI"), tflite_wrapper_rust::TfliteDelegate::Nnapi));
        assert!(matches!(parse_delegate("unknown"), tflite_wrapper_rust::TfliteDelegate::Cpu));
    }

    #[test]
    fn test_args_parsing_defaults_and_options() {
        let args = Args::try_parse_from(["har_safety_monitor"]).unwrap();
        assert_eq!(args.res_base_dir, None);
        assert_eq!(args.data_json_path, None);
        assert_eq!(args.artifact_base_path, None);
        assert_eq!(args.rois, None);
        assert!(!args.bgra);
        assert_eq!(args.harry_address, "127.0.0.1:50051");

        let args = Args::try_parse_from([
            "har_safety_monitor",
            "--res-base-dir",
            "/product/etc/harry/assets",
            "--rois",
            "0,300,500,400",
            "1400,300,520,400",
            "--bgra",
            "--harry-address",
            "192.168.1.1:50051",
        ])
        .unwrap();
        assert_eq!(args.res_base_dir, Some(PathBuf::from("/product/etc/harry/assets")));
        assert!(args.bgra);
        assert_eq!(args.harry_address, "192.168.1.1:50051");
        let rois = args.rois.unwrap();
        assert_eq!(rois.len(), 2);
        assert_eq!(rois[0], har_screencap::Rect { x: 0, y: 300, width: 500, height: 400 });
        assert_eq!(rois[1], har_screencap::Rect { x: 1400, y: 300, width: 520, height: 400 });

        let args_short =
            Args::try_parse_from(["har_safety_monitor", "-r", "/custom/assets"]).unwrap();
        assert_eq!(args_short.res_base_dir, Some(PathBuf::from("/custom/assets")));
    }
}
