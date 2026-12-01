/*
 * Copyright (C) 2026 The Android Open Source Project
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

#[cfg(test)]
mod occlusion_tests {
    use crate::shared::TelltaleState;
    use crate::telltale_monitoring::{load_data_json, start_telltale_monitoring_thread};
    use harry_control_api::debug::MoveBuggyRequest;
    use harry_control_api::vehicle_data::{
        PublishTelltaleStatus, PublishVehicleDataRequest, TellTaleStatus, Telltale,
    };
    use harry_control_api::{DebugCallback, VehicleDataCallback};
    use harry_grpcio_client::combined_client::CombinedClient;
    use tempfile::{tempdir, TempDir};

    use std::path::PathBuf;
    use std::sync::{mpsc, Arc};
    use std::thread;
    use std::time::Duration;

    // Coordinates adjusted to account for Cuttlefish display layout drift.
    const BRAKE_TELLTALE_X: u32 = 1289;
    const BRAKE_TELLTALE_Y: u32 = 643;
    const APEX_ASSETS_PATH: &str =
        "/apex/com.google.sdv.display_safety.har/etc/harry/assets/common/artifacts/display-2";

    struct CleanupGuard {
        harry_client: std::sync::Arc<CombinedClient>,
        _temp_dir: TempDir,
    }

    impl Drop for CleanupGuard {
        fn drop(&mut self) {
            log::info!("CleanupGuard: Cleaning up states...");
            let _ = self.harry_client.move_buggy(MoveBuggyRequest {
                x: -9999.0,
                y: -9999.0,
                telltale_name: None,
            });
            let _ = self.harry_client.publish_vehicle_data(
                PublishVehicleDataRequest::TelltaleStatus(PublishTelltaleStatus {
                    topic: Telltale::Brake,
                    status: TellTaleStatus { alert: false },
                }),
            );
            thread::sleep(Duration::from_millis(200));
        }
    }

    fn print_ascii_art(
        data: &[u8],
        width: usize,
        _height: usize,
        roi_x: u32,
        roi_y: u32,
        size: u32,
    ) {
        println!("ASCII Art of ROI at ({}, {}):", roi_x, roi_y);
        for y in roi_y..roi_y + size {
            let mut line = String::new();
            for x in roi_x..roi_x + size {
                let pixel_idx = (y as usize * width + x as usize) * 4;
                if pixel_idx + 3 < data.len() {
                    let b = data[pixel_idx];
                    let g = data[pixel_idx + 1];
                    let r = data[pixel_idx + 2];
                    // Simple red detection
                    if r > 50 && (r as f32) > (g as f32 * 1.2) && (r as f32) > (b as f32 * 1.2) {
                        line.push('X');
                    } else if r > 20 || g > 20 || b > 20 {
                        line.push('.');
                    } else {
                        line.push(' ');
                    }
                } else {
                    line.push(' ');
                }
            }
            println!("{}", line);
        }
    }

    fn run_occlusion_test_flow(harry_client: Arc<CombinedClient>) {
        let temp_dir = tempdir().expect("Failed to create temporary directory");
        let apex_dir = PathBuf::from(APEX_ASSETS_PATH);
        let temp_artifacts_dir = temp_dir.path().join("artifacts");
        let temp_telltale_dir = temp_artifacts_dir.join("telltale");
        std::fs::create_dir_all(&temp_telltale_dir).expect("Failed to create temp telltale dir");
        let temp_png_path = temp_telltale_dir.join("brake.png");
        let original_png_path = apex_dir.join("telltale/brake.png");
        std::fs::copy(&original_png_path, &temp_png_path)
            .expect("Failed to copy brake.png from APEX");
        println!(
            "Copied original PNG artifact from {} to {}",
            original_png_path.display(),
            temp_png_path.display()
        );

        let mut data_json = match load_data_json(&apex_dir.join("data.json")) {
            Ok(data) => data,
            Err(e) => {
                panic!("Failed to load data.json config: {:?}", e);
            }
        };

        let brake_y = BRAKE_TELLTALE_Y;

        // Adjust coordinates to account for Cuttlefish display layout drift.
        for element in &mut data_json.static_ui_elements {
            if element.name == "telltale/brake" {
                element.x = BRAKE_TELLTALE_X;
                element.y = brake_y;
                element.cv_task = Some(har_cv::WatcherTask::TemplateMatch {
                    template_id: "telltale/brake".to_string(),
                    threshold: 0.9,
                });
            }
        }

        // Write to temporary data.json
        let temp_data_json_path = temp_dir.path().join("occlusion_test_data.json");
        let temp_json_content = serde_json::to_string_pretty(&data_json)
            .expect("Failed to serialize modified data.json");
        std::fs::write(&temp_data_json_path, temp_json_content)
            .expect("Failed to write temporary data.json");

        // Instantiate CleanupGuard for RAII safety
        let _cleanup_guard =
            CleanupGuard { harry_client: harry_client.clone(), _temp_dir: temp_dir };

        // 4. Initialize states
        let mut telltale_vehicle_data_state = TelltaleState::new();
        for element in &data_json.static_ui_elements {
            telltale_vehicle_data_state.add(element.name.clone(), false);
        }

        // 5. Start safety monitor thread in-process
        let (buffer_tx, buffer_rx) = mpsc::channel::<TelltaleState>();

        #[cfg(tflite)]
        start_telltale_monitoring_thread(
            temp_data_json_path,
            temp_artifacts_dir,
            None,
            tflite_wrapper_rust::TfliteDelegate::Cpu,
            false,
            buffer_tx,
        );

        // Make sure we start clean (Brake telltale = false, buggy icon = hidden)
        harry_client
            .move_buggy(MoveBuggyRequest { x: -1000.0, y: -1000.0, telltale_name: None })
            .expect("Failed to hide buggy");
        harry_client
            .publish_vehicle_data(PublishVehicleDataRequest::TelltaleStatus(
                PublishTelltaleStatus {
                    topic: Telltale::Brake,
                    status: TellTaleStatus { alert: false },
                },
            ))
            .expect("Failed to clear telltale");

        // Wait up to 5 seconds for the Brake telltale to go off initially
        let start_wait = std::time::Instant::now();
        let mut brake_visible = true;
        while start_wait.elapsed() < std::time::Duration::from_secs(5) {
            if let Ok(states) = buffer_rx.recv_timeout(std::time::Duration::from_millis(200)) {
                brake_visible = states.get_value(&"telltale/brake".to_string());
                if !brake_visible {
                    break;
                }
            }
        }
        assert!(!brake_visible, "Brake telltale should be off initially");

        // --- Phase 2: Verify matching telltale (ON on screen, expected ON) ---
        println!("Activating Brake telltale...");
        harry_client
            .publish_vehicle_data(PublishVehicleDataRequest::TelltaleStatus(
                PublishTelltaleStatus {
                    topic: Telltale::Brake,
                    status: TellTaleStatus { alert: true },
                },
            ))
            .expect("Failed to activate telltale");

        // Wait up to 5 seconds for the Brake telltale to be detected on screen
        let start_wait = std::time::Instant::now();
        let mut brake_visible = false;
        while start_wait.elapsed() < std::time::Duration::from_secs(5) {
            match buffer_rx.recv_timeout(std::time::Duration::from_millis(200)) {
                Ok(states) => {
                    brake_visible = states.get_value(&"telltale/brake".to_string());
                    println!("Brake telltale visibility update: {}", brake_visible);
                    if brake_visible {
                        break;
                    }
                }
                Err(e) => {
                    println!("Recv timeout/error waiting for Brake: {:?}", e);
                }
            }
        }
        if !brake_visible {
            println!(
                "Brake telltale NOT detected. Saving debug screenshot and analyzing pixels..."
            );
            if let Ok(buffers) = har_screencap::screencap_device_to_buffers(
                std::path::Path::new("/dev/dri/card0"),
                &[],
            ) {
                for (idx, buffer) in buffers.iter().enumerate() {
                    let path =
                        _cleanup_guard._temp_dir.path().join(format!("debug_screenshot_{idx}.bmp"));
                    if let Ok(bmp) = har_screencap::make_bmp(
                        buffer.data(),
                        buffer.width(),
                        buffer.pixel_format(),
                    ) {
                        let _ = std::fs::write(&path, bmp);
                        println!("Saved debug screenshot to {}", path.display());
                    }
                    let width = buffer.width();
                    let height = buffer.height();
                    let data = buffer.data();
                    print_ascii_art(
                        data,
                        width as usize,
                        height as usize,
                        BRAKE_TELLTALE_X,
                        BRAKE_TELLTALE_Y,
                        50,
                    );

                    // Also print a simple grid of red pixel counts
                    println!("Plane {idx}: Grid scan for red pixels:");
                    for gy in (BRAKE_TELLTALE_Y..BRAKE_TELLTALE_Y + 50).step_by(5) {
                        let mut line = String::new();
                        for gx in (BRAKE_TELLTALE_X..BRAKE_TELLTALE_X + 50).step_by(5) {
                            let mut red_count = 0;
                            for dy in 0..5 {
                                for dx in 0..5 {
                                    let px = gx + dx;
                                    let py = gy + dy;
                                    let pixel_idx =
                                        (py as usize * width as usize + px as usize) * 4;
                                    if pixel_idx + 3 < data.len() {
                                        let b = data[pixel_idx];
                                        let g = data[pixel_idx + 1];
                                        let r = data[pixel_idx + 2];
                                        if r > 50
                                            && (r as f32) > (g as f32 * 1.2)
                                            && (r as f32) > (b as f32 * 1.2)
                                        {
                                            red_count += 1;
                                        }
                                    }
                                }
                            }
                            if red_count > 0 {
                                line.push_str(&format!("{:02} ", red_count));
                            } else {
                                line.push_str("   ");
                            }
                        }
                        println!("{}", line);
                    }
                }
            }
        }
        assert!(brake_visible, "Brake telltale should be detected on screen");

        // --- Phase 3: Inject Occlusion Mismatch ---
        // Find Brake telltale coords
        let brake_element = data_json
            .static_ui_elements
            .iter()
            .find(|e| e.name == "telltale/brake")
            .expect("telltale/brake not found in config static_ui_elements");

        println!(
            "Brake element in Phase 3: x={}, y={}, w={}, h={}",
            brake_element.x, brake_element.y, brake_element.width, brake_element.height
        );
        let buggy_width = 30;
        let buggy_height = 30;
        let buggy_x = (brake_element.x + (brake_element.width - buggy_width) / 2) as f32;
        let buggy_y = (brake_element.y + (brake_element.height - buggy_height) / 2) as f32;
        // Drain any stale updates from the receiver before moving the buggy
        while buffer_rx.try_recv().is_ok() {}

        println!(
            "Moving buggy icon to occlude Brake telltale at center ({}, {})...",
            buggy_x, buggy_y
        );
        harry_client
            .move_buggy(MoveBuggyRequest { x: buggy_x, y: buggy_y, telltale_name: None })
            .expect("Failed to move buggy to telltale");

        // Wait up to 5 seconds for the next update(s) to verify that the telltale is no longer detected.
        let start_wait = std::time::Instant::now();
        let mut brake_visible = true;
        while start_wait.elapsed() < std::time::Duration::from_secs(5) {
            if let Ok(states) = buffer_rx.recv_timeout(std::time::Duration::from_millis(200)) {
                brake_visible = states.get_value(&"telltale/brake".to_string());
                if !brake_visible {
                    break;
                }
            }
        }
        if brake_visible && std::env::var("HAR_DEBUG_SCREENSHOT").is_ok() {
            println!("Brake telltale STILL detected after occlusion. Saving debug screenshot...");
            if let Ok(buffers) = har_screencap::screencap_device_to_buffers(
                std::path::Path::new("/dev/dri/card0"),
                &[],
            ) {
                for (idx, buffer) in buffers.iter().enumerate() {
                    let path = _cleanup_guard
                        ._temp_dir
                        .path()
                        .join(format!("occluded_screenshot_{idx}.bmp"));
                    if let Ok(bmp) = har_screencap::make_bmp(
                        buffer.data(),
                        buffer.width(),
                        buffer.pixel_format(),
                    ) {
                        let _ = std::fs::write(&path, bmp);
                        println!("Saved occluded screenshot to {}", path.display());
                    }
                }
            }
        }
        assert!(
            !brake_visible,
            "Brake telltale should NOT be detected when occluded by buggy icon"
        );
    }

    #[test]
    fn test_telltale_monitoring_both_paths() {
        har_log::init_logger("har-safety-monitor-test");
        std::env::set_var("HAR_DEBUG_SCREENSHOT", "true");

        // 1. Skip test if harry is not running
        if let Ok(Some(val)) =
            rustutils::android::system_properties::read("harplatform.grpc.started")
        {
            if val != "true" {
                println!("Skipping test: harplatform.grpc.started is {val}");
                return;
            }
        } else {
            println!("Skipping test: harplatform.grpc.started property not found");
            return;
        }

        let harry_address = "127.0.0.1:50051";
        let harry_client = Arc::new(CombinedClient::connect(harry_address));
        println!("Connected to Harry gRPC server at {}", harry_address);

        // First path: CV path (dynamic ROI enabled)
        log::info!("Running test with HAR_TEST_OVERRIDE_DYNAMIC_MONITORING=true");
        std::env::set_var("HAR_TEST_OVERRIDE_DYNAMIC_MONITORING", "true");
        run_occlusion_test_flow(harry_client.clone());

        // Second path: Static fallback path (dynamic ROI disabled)
        log::info!("Running test with HAR_TEST_OVERRIDE_DYNAMIC_MONITORING=false");
        std::env::set_var("HAR_TEST_OVERRIDE_DYNAMIC_MONITORING", "false");
        run_occlusion_test_flow(harry_client);

        // Cleanup
        std::env::remove_var("HAR_TEST_OVERRIDE_DYNAMIC_MONITORING");
        std::env::remove_var("HAR_DEBUG_SCREENSHOT");
    }

    #[test]
    fn test_inspect_screenshot() {
        let temp_dir = tempdir().expect("Failed to create temporary directory");
        let bmp_path = temp_dir.path().join("occluded_screenshot_1.bmp");
        if !bmp_path.exists() {
            println!("Screenshot {} does not exist", bmp_path.display());
            return;
        }
        let data = std::fs::read(&bmp_path).expect("Failed to read BMP");
        if data.len() < 54 {
            println!("Invalid BMP size");
            return;
        }
        let width = u32::from_le_bytes([data[18], data[19], data[20], data[21]]) as usize;
        let height = u32::from_le_bytes([data[22], data[23], data[24], data[25]]) as usize;
        println!("BMP Dimensions: {}x{}", width, height);

        let pixel_data_offset =
            u32::from_le_bytes([data[10], data[11], data[12], data[13]]) as usize;
        let pixel_data = &data[pixel_data_offset..];

        let mut colors = std::collections::HashMap::new();
        for y in 24..74 {
            if y >= height {
                continue;
            }
            let bmp_y = height - 1 - y;
            let row_start = bmp_y * width * 4;
            for x in 1289..1339 {
                if x >= width {
                    continue;
                }
                let pixel_idx = row_start + x * 4;
                if pixel_idx + 3 < pixel_data.len() {
                    let b = pixel_data[pixel_idx];
                    let g = pixel_data[pixel_idx + 1];
                    let r = pixel_data[pixel_idx + 2];
                    if r > 20 || g > 20 || b > 20 {
                        *colors.entry((r, g, b)).or_insert(0) += 1;
                    }
                }
            }
        }

        let mut sorted_colors: Vec<_> = colors.into_iter().collect();
        sorted_colors.sort_by(|a, b| b.1.cmp(&a.1));
        println!("Unique colors in ROI (R, G, B): count");
        for (color, count) in sorted_colors.iter().take(20) {
            println!("{:?}: {}", color, count);
        }
    }
}
