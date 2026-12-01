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

//! This module contains the logic for monitoring telltales on the screen.

#![allow(dead_code)]

use crate::shared::TelltaleState;
use har_correlation_filter_algorithm::CorrelationFilterMatch;
use har_static_pixel_check_algorithm::StaticPixelCheck;
use har_telltale_algorithm_interface::TelltaleAlgorithm;
#[cfg(tflite)]
use har_tflite_inference_algorithm::TfliteInference;
use image::io::Reader as ImageReader;
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::fs;
use std::path::Path;
use std::path::PathBuf;
use std::sync::mpsc::Sender;
use std::thread;
use std::time::{Duration, Instant};
#[cfg(tflite)]
use tflite_wrapper_rust::{TfliteDelegate, TfliteWrapper};
use tracing::instrument;

struct TelltaleContext {
    name: String,
    roi: har_screencap::Rect,
    algorithm: Box<dyn TelltaleAlgorithm>,
    last_detected: Option<Instant>,
}

#[derive(Serialize, Deserialize, Debug)]
pub struct StaticUiElement {
    pub x: u32,
    pub y: u32,
    pub width: u32,
    pub height: u32,
    pub name: String,
    #[cfg(cv)]
    #[serde(default)]
    pub cv_task: Option<har_cv::WatcherTask>,
    #[serde(default)]
    pub fade_out_ms: Option<u64>,
}

#[derive(Serialize, Deserialize, Debug)]
#[allow(dead_code)]
pub struct Screen {
    pub display: u32,
    pub width: u32,
    pub height: u32,
    pub dpi: f32,
    pub opaque_pixels_only: bool,
    pub driverui_health_pixel_coords: Vec<u32>,
    pub driverui_health_width: u32,
}

#[derive(Serialize, Deserialize, Debug)]
#[allow(dead_code)]
pub struct Build {
    pub figma_document_id: String,
    pub figma_document_name: String,
    pub figma_document_version: String,
    pub figma_document_modified: String,
    pub design_compiler_version: String,
}

#[derive(Serialize, Deserialize, Debug)]
#[allow(dead_code)]
pub struct DataJson {
    pub static_ui_elements: Vec<StaticUiElement>,
    pub screen: Screen,
    pub build: Build,
}

#[instrument]
pub fn load_data_json(
    path: &PathBuf,
) -> Result<DataJson, Box<dyn std::error::Error + Send + Sync>> {
    if !path.exists() {
        return Err(Box::new(std::io::Error::new(
            std::io::ErrorKind::NotFound,
            format!("File not found: {:#?}", path),
        )));
    }
    let file_content = fs::read_to_string(path)?;
    match serde_json::from_str(&file_content) {
        Ok(data_json) => Ok(data_json),
        Err(e) => {
            log::error!("Could not parse json file: {:#?}", e);
            Err(Box::new(e))
        }
    }
}

/// A TelltaleAlgorithm implementation that uses the har_cv library.
#[cfg(cv)]
struct CvAlgorithm {
    name: String,
    processor: har_cv::CvProcessor,
}

#[cfg(cv)]
impl TelltaleAlgorithm for CvAlgorithm {
    fn check(&mut self, buffer: &har_screencap::DisplayBuffer) -> bool {
        if let Ok(results) = self.processor.process(buffer) {
            for res in results {
                if res.watcher_id == self.name {
                    return res.is_matched;
                }
            }
        }
        false
    }
}

// Spawn a thread that will continuously compare the telltale golden image
// With the contents of the screen buffer.
#[cfg(tflite)]
#[instrument]
pub fn start_telltale_monitoring_thread(
    data_json_path: PathBuf,
    artifact_base_path: PathBuf,
    rois_override: Option<Vec<har_screencap::Rect>>,
    delegate: TfliteDelegate,
    _is_bgra: bool,
    states_tx: Sender<TelltaleState>,
) {
    start_telltale_monitoring_thread_internal(
        data_json_path,
        artifact_base_path,
        rois_override,
        Some(delegate),
        _is_bgra,
        states_tx,
    );
}

#[cfg(not(tflite))]
#[instrument]
pub fn start_telltale_monitoring_thread(
    data_json_path: PathBuf,
    artifact_base_path: PathBuf,
    rois_override: Option<Vec<har_screencap::Rect>>,
    _is_bgra: bool,
    states_tx: Sender<TelltaleState>,
) {
    start_telltale_monitoring_thread_internal(
        data_json_path,
        artifact_base_path,
        rois_override,
        None,
        _is_bgra,
        states_tx,
    );
}

#[cfg(tflite)]
type DelegateType = TfliteDelegate;
#[cfg(not(tflite))]
type DelegateType = ();

fn start_telltale_monitoring_thread_internal(
    data_json_path: PathBuf,
    artifact_base_path: PathBuf,
    rois_override: Option<Vec<har_screencap::Rect>>,
    _delegate: Option<DelegateType>,
    _is_bgra: bool,
    states_tx: Sender<TelltaleState>,
) {
    thread::spawn(move || {
        let _span = tracing::info_span!("telltale_monitoring_thread").entered();
        let data_json = match load_data_json(&data_json_path) {
            Ok(data) => data,
            Err(e) => {
                log::error!("Failed to load data.json: {}", e);
                return;
            }
        };

        // Initialize hashmap for tracking telltale visibility.
        let mut telltale_status = TelltaleState::new();
        let mut contexts: Vec<TelltaleContext> = Vec::new();

        #[cfg(tflite)]
        log::info!("TFLite support enabled for telltale monitoring.");

        let use_dynamic = match std::env::var("HAR_TEST_OVERRIDE_DYNAMIC_MONITORING") {
            Ok(val) => match val.as_str() {
                "true" => true,
                "false" => false,
                _ => display_safety_flags::sm_dynamic_roi_enabled(),
            },
            Err(_) => display_safety_flags::sm_dynamic_roi_enabled(),
        };
        for element in &data_json.static_ui_elements {
            telltale_status.add(element.name.clone(), false);

            // Use margin only if we want to support search/drift (e.g. for TFLite or manual override)
            // For the standard fallback, we prefer no margin and StaticPixelCheck for efficiency.
            let margin = if element.cv_task.is_some() && use_dynamic { 30 } else { 0 };
            let has_search_margin = margin > 0;

            let roi = har_screencap::Rect {
                x: element.x.saturating_sub(margin),
                y: element.y.saturating_sub(margin),
                width: element.width + 2 * margin,
                height: element.height + 2 * margin,
            };

            let mut algorithm: Option<Box<dyn TelltaleAlgorithm>> = None;

            if use_dynamic {
                // 1. Try CV Task if available
                #[cfg(cv)]
                if let Some(task) = element.cv_task.clone() {
                    let watcher = har_cv::Watcher {
                        id: element.name.clone(),
                        roi: har_screencap::Rect {
                            x: element.x,
                            y: element.y,
                            width: element.width,
                            height: element.height,
                        },
                        task: task.clone(),
                    };
                    let mut processor = har_cv::CvProcessor::new(vec![watcher]);

                    if let har_cv::WatcherTask::TemplateMatch { threshold, .. } = task {
                        let artifact_path =
                            artifact_base_path.join(&element.name).with_extension("png");
                        if let Ok(reader) = ImageReader::open(&artifact_path) {
                            if let Ok(img) = reader.decode() {
                                let pixels = img.to_rgba8().into_raw();
                                let filter = CorrelationFilterMatch::new(
                                    element.name.clone(),
                                    pixels,
                                    img.width() as usize,
                                    img.height() as usize,
                                    threshold,
                                );
                                processor.add_filter(element.name.clone(), filter);
                                log::info!(
                                    "Loaded correlation filter template for {}",
                                    element.name
                                );
                            }
                        }
                    }

                    algorithm =
                        Some(Box::new(CvAlgorithm { name: element.name.clone(), processor }));
                    log::info!("Initialized CV algorithm for {}", element.name);
                }

                // 2. Try TFLite if available and no CV task
                #[cfg(tflite)]
                if algorithm.is_none() {
                    if let Some(d) = _delegate {
                        let wrapper = TfliteWrapper::new();
                        let model_path =
                            artifact_base_path.join(&element.name).with_extension("tflite");
                        if model_path.exists() && wrapper.load_model(&model_path, d) {
                            wrapper.resize_input(0, roi.width as i32, roi.height as i32, 4);
                            log::info!(
                                "Loaded TFLite model for {} with delegate {:?}",
                                element.name,
                                d
                            );
                            algorithm = Some(Box::new(TfliteInference::new(
                                element.name.clone(),
                                wrapper,
                                roi,
                                _is_bgra,
                            )));
                        }
                    }
                }
            }

            // 3. Fallback to Correlation Filter or Static Match
            if algorithm.is_none() {
                let artifact_path = artifact_base_path.join(&element.name).with_extension("png");
                let artifact_data = match ImageReader::open(&artifact_path) {
                    Ok(reader) => match reader.decode() {
                        Ok(img) => {
                            if img.width() == element.width && img.height() == element.height {
                                Some((img.width(), img.height(), img.to_rgba8().into_raw()))
                            } else {
                                log::error!(
                                    "Artifact {} has different dimensions than expected. Expected {}x{}, got {}x{}",
                                    element.name,
                                    element.width,
                                    element.height,
                                    img.width(),
                                    img.height()
                                );
                                None
                            }
                        }
                        Err(e) => {
                            log::error!("Failed to decode artifact {}: {}", element.name, e);
                            None
                        }
                    },
                    Err(e) => {
                        log::error!("Failed to open artifact {}: {}", artifact_path.display(), e);
                        None
                    }
                };

                if let Some((width, height, pixels)) = artifact_data {
                    // Use Correlation Filter if we have a search margin, else Static
                    if has_search_margin {
                        algorithm = Some(Box::new(CorrelationFilterMatch::new(
                            element.name.clone(),
                            pixels,
                            width as usize,
                            height as usize,
                            0.9, // Default threshold
                        )));
                        log::info!("Initialized Correlation Filter for {}", element.name);
                    } else {
                        algorithm = Some(Box::new(StaticPixelCheck::new(
                            pixels,
                            width as usize,
                            height as usize,
                        )));
                        log::info!("Initialized Static Pixel Check for {}", element.name);
                    }
                }
            }

            if let Some(algorithm) = algorithm {
                contexts.push(TelltaleContext {
                    name: element.name.clone(),
                    roi,
                    algorithm,
                    last_detected: None,
                });
            }
        }

        let is_override = rois_override.is_some();
        let rois: Vec<har_screencap::Rect> = if let Some(ref overrides) = rois_override {
            overrides.clone()
        } else {
            contexts.iter().map(|ctx| ctx.roi).collect()
        };

        if is_override {
            log::info!("Monitoring in Search Mode with {} custom ROIs", rois.len());
        } else {
            log::info!("Monitoring in Default Mode with {} static ROIs", rois.len());
        }

        let mut consecutive_empty_buffers = 0;
        let screencapper = match har_screencap::Screencapper::new(Path::new("/dev/dri/card0")) {
            Ok(s) => s,
            Err(e) => {
                log::error!("Failed to initialize screencapper: {}", e);
                return;
            }
        };

        loop {
            let loop_start = Instant::now();
            let screencap_start = Instant::now();
            let screencap_result = match screencapper.capture_buffers_roi(&rois) {
                Ok(res) => res,
                Err(e) => {
                    log::debug!("Failed to capture screen: {}", e);
                    thread::sleep(Duration::from_secs(1));
                    continue;
                }
            };
            let screencap_duration = screencap_start.elapsed();

            if screencap_result.is_empty() {
                consecutive_empty_buffers += 1;
                if consecutive_empty_buffers <= 1 {
                    log::error!("screencap returned no buffers");
                }
                thread::sleep(Duration::from_secs(1));
                continue;
            } else if consecutive_empty_buffers > 0 {
                log::info!(
                    "screencap recovered after {} consecutive failures",
                    consecutive_empty_buffers
                );
                consecutive_empty_buffers = 0;
            }

            let processing_start = Instant::now();

            // Parallel algorithm dispatch
            let results: Vec<(String, bool)> = contexts
                .par_iter_mut()
                .map(|ctx| {
                    let mut is_on_screen = false;

                    // Determine which captured buffers we should check for this telltale.
                    let buffers_to_check: Vec<&har_screencap::DisplayBuffer> = if is_override {
                        // Search Mode: Check all captured buffers.
                        screencap_result.iter().collect()
                    } else {
                        // Default Mode: Check all planes that have this telltale's ROI.
                        screencap_result.iter().filter(|b| b.roi() == Some(ctx.roi)).collect()
                    };

                    for screenshot_buffer in buffers_to_check {
                        if ctx.algorithm.check(screenshot_buffer) {
                            is_on_screen = true;
                            break;
                        }
                    }

                    if is_on_screen {
                        ctx.last_detected = Some(Instant::now());
                    } else if let Some(last_time) = ctx.last_detected {
                        if last_time.elapsed()
                            < Duration::from_millis(crate::shared::MONITOR_HOLD_TIME_MS)
                        {
                            is_on_screen = true;
                        }
                    }

                    (ctx.name.clone(), is_on_screen)
                })
                .collect();

            for (name, is_on_screen) in results {
                telltale_status.set_value(name, is_on_screen);
            }

            let processing_duration = processing_start.elapsed();
            let total_loop_duration = loop_start.elapsed();
            if total_loop_duration > Duration::from_millis(200) {
                log::warn!(
                    "Monitoring loop slow: total={:?}, screencap={:?}, processing={:?}",
                    total_loop_duration,
                    screencap_duration,
                    processing_duration
                );
            }

            if states_tx.send(telltale_status.clone()).is_err() {
                log::info!("Receiver dropped, exiting monitoring loop.");
                break;
            }
            thread::sleep(Duration::from_millis(crate::shared::MONITOR_LOOP_SLEEP_MS));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_load_data_json_success() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("data.json");
        let mut file = File::create(&file_path).unwrap();
        writeln!(
            file,
            r#"{{
                "static_ui_elements": [],
                "screen": {{
                    "display": 0,
                    "width": 0,
                    "height": 0,
                    "dpi": 0.0,
                    "opaque_pixels_only": false,
                    "driverui_health_pixel_coords": [],
                    "driverui_health_width": 0
                }},
                "build": {{
                    "figma_document_id": "",
                    "figma_document_name": "",
                    "figma_document_version": "",
                    "figma_document_modified": "",
                    "design_compiler_version": ""
                }}
            }}"#
        )
        .unwrap();

        let result = load_data_json(&file_path);
        assert!(result.is_ok());
    }

    #[test]
    fn test_load_data_json_file_not_found() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("non_existent_data.json");
        let result = load_data_json(&file_path);
        assert!(result.is_err());
    }

    #[test]
    fn test_load_data_json_invalid_json() {
        let dir = tempdir().unwrap();
        let file_path = dir.path().join("invalid_data.json");
        let mut file = File::create(&file_path).unwrap();
        writeln!(file, r#"{{"invalid_json": "test"}}"#).unwrap();

        let result = load_data_json(&file_path);
        assert!(result.is_err());
    }
}
