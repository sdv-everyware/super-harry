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

use crate::compiler_data::compiler_data::CompilerResult;
use crate::CompilerActions;
use harry::reducer::Actions;
use image::save_buffer_with_format;
use log::info;
use serde::Serialize;
use std::path::Path;
use std::sync::mpsc::{Receiver, Sender};
use std::thread;
use std::thread::JoinHandle;

/// Processes state action side-effects.
pub struct CompilerResultProcessor {
    rx: Receiver<CompilerResult>,
    pub actions: Sender<Actions<CompilerActions>>,
}

#[derive(Debug, Clone, Serialize)]
struct ElementOutput {
    x: u32,
    y: u32,
    width: u32,
    height: u32,
    name: String,
}

#[derive(Debug, Clone, Serialize)]
struct ScreenOutput {
    display: u32,
    width: u32,
    height: u32,
    dpi: f32,
    opaque_pixels_only: bool,
    driverui_health_pixel_coords: Vec<u32>,
    driverui_health_width: u32,
}

#[derive(Debug, Clone, Serialize)]
struct BuildOutput {
    figma_document_id: String,
    figma_document_name: String,
    figma_document_version: String,
    figma_document_modified: String,
    design_compiler_version: String,
}

#[derive(Debug, Clone, Serialize)]
struct CompilerOutput {
    static_ui_elements: Vec<ElementOutput>,
    screen: ScreenOutput,
    build: BuildOutput,
}

fn save_image(path_str: String, width: usize, height: usize, buf: &[u8]) {
    let path = Path::new(&path_str);
    let prefix = path.parent().unwrap();
    std::fs::create_dir_all(prefix).unwrap();

    let _ = save_buffer_with_format(
        path,
        buf,
        width as u32,
        height as u32,
        image::ColorType::Rgba8,
        image::ImageFormat::Png,
    );

    info!("Saved image {} {}x{}", path_str, width, height);
}

impl CompilerResultProcessor {
    pub fn new(rx: Receiver<CompilerResult>, actions: Sender<Actions<CompilerActions>>) -> Self {
        CompilerResultProcessor { rx, actions }
    }
    /// Starts the side-effect processor. Consumes self.
    pub fn execute(self) -> JoinHandle<()> {
        thread::spawn(move || {
            for compiler_result in self.rx {
                let mut elements: Vec<ElementOutput> = vec![];

                let output_dir = compiler_result.output_options.artifacts_dir;
                let path = Path::new(&output_dir);
                let prefix = path.parent().unwrap();
                std::fs::create_dir_all(prefix).unwrap();

                if let Some(screenshot_on) = &compiler_result.design_root.screenshot_on {
                    save_image(
                        format!("{}/screenshot_all_on.png", output_dir),
                        screenshot_on.width,
                        screenshot_on.height,
                        &screenshot_on.bytes,
                    );
                } else {
                    panic!("No screenshot_on image data to write to file.")
                }

                if let Some(screenshot_off) = compiler_result.design_root.screenshot_off {
                    save_image(
                        format!("{}/screenshot_all_off.png", output_dir),
                        screenshot_off.width,
                        screenshot_off.height,
                        &screenshot_off.bytes,
                    );
                } else {
                    panic!("No screenshot_off image data to write to file.")
                }

                for node in compiler_result.safety_critical_elements {
                    elements.push(ElementOutput {
                        x: node.x as u32,
                        y: node.y as u32,
                        width: node.width as u32,
                        height: node.height as u32,
                        name: node.name.clone(),
                    });
                    let output_path = format!("{}/{}.png", output_dir, node.name);
                    let path = Path::new(&output_path);
                    let prefix = path.parent().unwrap();
                    std::fs::create_dir_all(prefix).unwrap();

                    let image = &node.image;
                    save_image(
                        format!("{}/{}.png", output_dir, node.name),
                        node.width,
                        node.height,
                        image,
                    );

                    let screenshot = &node.screenshot;
                    save_image(
                        format!("{}/{}-screenshot.png", output_dir, node.name),
                        screenshot.width,
                        screenshot.height,
                        screenshot.bytes.as_slice(),
                    );
                }

                // NOTE(johnoneil): We sort the output vector here to maintain
                // deterministic output. This is strictly not necessary, but
                // makes reading and debugging downstream pipeline artifacts easier.
                elements.sort_by(|a, b| {
                    a.name.partial_cmp(&b.name).unwrap_or(std::cmp::Ordering::Greater)
                });

                let compiler_output = CompilerOutput {
                    static_ui_elements: elements.clone(),
                    screen: ScreenOutput {
                        display: compiler_result.design_root.display as u32,
                        width: compiler_result.design_root.width as u32,
                        height: compiler_result.design_root.height as u32,
                        dpi: compiler_result.design_root.dpi.parse::<f32>().unwrap(),
                        opaque_pixels_only: compiler_result.design_root.opaque_pixels_only,
                        driverui_health_pixel_coords: compiler_result
                            .design_root
                            .driverui_health_pixel_coords,
                        driverui_health_width: compiler_result.design_root.driverui_health_width
                            as u32,
                    },
                    build: BuildOutput {
                        figma_document_id: compiler_result.design_root.document_id,
                        figma_document_name: compiler_result.design_root.doc_name,
                        figma_document_version: compiler_result.design_root.doc_version,
                        figma_document_modified: compiler_result.design_root.doc_last_modified,
                        design_compiler_version: "1.0.0".to_string(),
                    },
                };

                let data_output = format!("{}/data.json", output_dir);
                let path = Path::new(&data_output);
                std::fs::write(
                    path,
                    serde_json::to_string_pretty(&compiler_output).expect("failed to write output"),
                )
                .expect("Error writing output JSON");
            }

            info!("Compiler result processor completed.");
            // We received and processed everything we needed. Tell the reducer to stop.
            self.actions.send(Actions::Exit).expect("Failure sending data.");
        })
    }
}
