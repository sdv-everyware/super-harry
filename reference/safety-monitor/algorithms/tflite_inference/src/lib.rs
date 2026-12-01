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

//! TFLite inference algorithm for telltale monitoring.

use drm::buffer::DrmFourcc;
use har_screencap::DisplayBuffer;
use har_telltale_algorithm_interface::TelltaleAlgorithm;
use tflite_wrapper_rust::TfliteWrapper;
use zerocopy::IntoBytes;

/// Algorithm that uses a TensorFlow Lite model to detect a telltale.
pub struct TfliteInference {
    name: String,
    wrapper: TfliteWrapper,
    input_buffer: Vec<f32>,
    previous_roi_data: Vec<u8>,
    previous_raw_result: bool,
    is_bgra: bool,
}

impl TfliteInference {
    /// Creates a new TfliteInference instance.
    pub fn new(
        name: String,
        wrapper: TfliteWrapper,
        roi: har_screencap::Rect,
        is_bgra: bool,
    ) -> Self {
        Self {
            name,
            wrapper,
            input_buffer: Vec::with_capacity(roi.width as usize * roi.height as usize * 4),
            previous_roi_data: Vec::new(),
            previous_raw_result: false,
            is_bgra,
        }
    }
}

impl TelltaleAlgorithm for TfliteInference {
    fn check(&mut self, buffer: &DisplayBuffer) -> bool {
        let mut inference_result = false;

        // TFLite path with change detection
        if self.previous_roi_data == buffer.data() {
            inference_result = self.previous_raw_result;
        } else {
            self.previous_roi_data.clear();
            self.previous_roi_data.extend_from_slice(buffer.data());

            // Convert to float and run inference
            let input_floats = &mut self.input_buffer;
            input_floats.clear();

            let is_xrgb = matches!(buffer.pixel_format(), DrmFourcc::Xrgb8888);

            if self.is_bgra {
                for chunk in buffer.data().chunks(4) {
                    // TFLite model expects RGBA
                    input_floats.push(chunk[2] as f32 / 255.0); // R
                    input_floats.push(chunk[1] as f32 / 255.0); // G
                    input_floats.push(chunk[0] as f32 / 255.0); // B
                    if is_xrgb {
                        input_floats.push(1.0);
                    } else {
                        input_floats.push(chunk[3] as f32 / 255.0);
                    }
                }
            } else {
                for &pixel in buffer.data().iter() {
                    input_floats.push(pixel as f32 / 255.0);
                }
            }

            let input_data = input_floats.as_bytes();

            if self.wrapper.copy_input(0, input_data) {
                if self.wrapper.invoke() {
                    let score = self.wrapper.get_output_value(0);
                    inference_result = score > 0.5;
                    if inference_result {
                        log::info!(
                            "TFLite inference succeeded for {}. Score: {}",
                            self.name,
                            score
                        );
                    } else if score > 0.01 {
                        log::info!("TFLite inference low score for {}: {}", self.name, score);
                    }
                } else {
                    log::info!("TFLite inference failed for {}", self.name);
                }
            } else {
                log::info!("There is a TFLite error for {}", self.name);
            }
            self.previous_raw_result = inference_result;
        }

        inference_result
    }
}
