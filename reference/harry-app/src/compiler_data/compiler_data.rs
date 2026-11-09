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

//use harry::renderer::Screenshot;
use har_platform_api::graphics::Screenshot;

/// Metadata describing an individual Safety Critical or Regulatory screen element.
#[derive(Debug, Hash, Eq, PartialEq)]
pub struct SafetyCriticalElement {
    /// The id of the element, extracted from a figma node.
    pub name: String,
    /// the absolute position X of the element relative to the design root node in pixels.
    pub x: usize,
    /// the absolute position Y of the element relative to the design root node in pixels.
    pub y: usize,
    /// the absolute width of the element in pixels.
    pub width: usize,
    /// the absolute height of the element in pixels.
    pub height: usize,
    /// Basic image data of the element itself, with alpha carrying pixel of interest information.
    pub image: Vec<u8>,
    /// Full UI screenshot with the element turned on.
    pub screenshot: Screenshot,
}

/// Information specific to the Design root, which is typically the entire UI design.
#[derive(Debug, Hash, Eq, PartialEq)]
pub struct DesignRoot {
    /// target display of the design
    pub display: usize,
    /// root node offset x.
    pub x: usize,
    /// root node offset y.
    pub y: usize,
    /// width of the root node (basically display width in pixels).
    pub width: usize,
    /// height of the root node (basically display height in pixels).
    pub height: usize,
    /// screenshot of the entire display with safety elements OFF.
    pub screenshot_off: Option<Screenshot>,
    /// screenshot of the entire display with safety elements ON.
    pub screenshot_on: Option<Screenshot>,
    /// Figma (or other) document unique ID.
    pub document_id: String,
    /// The Display Scaling in dpi
    pub dpi: String,
    /// Flag to test only opaque pixels
    pub opaque_pixels_only: bool,
    /// The Name of the Figma document.
    pub doc_name: String,
    /// Version number of the Figma document.
    pub doc_version: String,
    /// Last modification date of the Figma document.
    pub doc_last_modified: String,
    /// Pixel coordinates for DriverUI health monitoring information
    pub driverui_health_pixel_coords: Vec<u32>,
    /// Length of the health monitoring telltale in pixels
    pub driverui_health_width: usize,
}

/// Output specific options. Paths and so forth.
#[derive(Debug, Hash, Eq, PartialEq)]
pub struct CompilationOutputOptions {
    // TODO: We should use Rust `Path` structs. It is more complex, but ports better across platforms.
    /// Path to where design artifacts will be written.
    pub artifacts_dir: String,
}

/// The results of safety compilation.
#[derive(Debug, Hash, Eq, PartialEq)]
pub struct CompilerResult {
    /// All compiled safety critical or regulatory elements.
    pub safety_critical_elements: Vec<SafetyCriticalElement>,
    /// The root of the design. All element metadata is relative to this root.
    pub design_root: DesignRoot,
    /// Available compilation options (path to generated artifacts, etc.)
    pub output_options: CompilationOutputOptions,
}
