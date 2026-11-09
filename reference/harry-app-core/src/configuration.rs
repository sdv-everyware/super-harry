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

use har_platform_api::error::Error;
use log::info;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::net::SocketAddr;

/// Represents the raw application configuration deserialized directly from a JSON file.
///
/// This struct mirrors the expected JSON structure, using `Option` and `serde(default)`
/// for fields that might be omitted in the file. It's intended to be converted into
/// the validated `HarryAppOptions` struct using `TryInto`, which enforces required fields.
#[derive(Debug, Serialize, Deserialize)]
pub struct HarryAppOptionsJson {
    /// Configuration for each display connected to the application.
    /// Must contain at least one display configuration. Required at runtime.
    pub displays: Vec<DisplayConfig>,
    /// The primary document ID to be loaded by Harry. Required at runtime.
    pub document_id: String,
    /// Optional document ID to be loaded as a splash screen before the main document.
    #[serde(default)]
    pub splash_document_id: Option<String>,
    /// File path to the chimes configuration JSON. Required at runtime.
    pub chimes_config_file_path: String,
    /// File path to the camera configuration JSON. Required at runtime.
    pub camera_config_file_path: String,
    /// IP address and port for the RPC server. Required at runtime.
    pub rpc_server_addresses: Vec<SocketAddr>,
    /// Path to the directory containing localization resource files. Required at runtime.
    pub locales_path: String,
    /// Path to the directory containing fonts. Required at runtime.
    pub fonts_path: String,
    /// Optional: A list of input devices to use. If not specified, the application will try to
    /// use all input devices.
    #[serde(default)]
    pub input_devices: Option<Vec<InputDeviceConfig>>,
    /// Optional path to the ADAS Visualization assets directory.
    #[serde(default)]
    pub adas_viz_path: Option<String>,
    /// Optional configuration for external render scenes.
    #[serde(default)]
    pub external_scenes: Option<Vec<ExternalSceneConfig>>,
}

impl TryInto<HarryAppOptions> for HarryAppOptionsJson {
    type Error = &'static str;

    fn try_into(self) -> Result<HarryAppOptions, Self::Error> {
        Ok(HarryAppOptions {
            displays: if !self.displays.is_empty() {
                self.displays
            } else {
                return Err("Missing displays: 'displays'");
            },
            document_id: self.document_id,
            // Optional
            splash_document_id: self.splash_document_id,
            chimes_config_file_path: self.chimes_config_file_path,
            camera_config_file_path: self.camera_config_file_path,
            locales_path: self.locales_path,
            fonts_path: self.fonts_path,
            input_devices: self.input_devices,
            rpc_server_addresses: self.rpc_server_addresses,
            adas_viz_path: self.adas_viz_path,
            external_scenes: self.external_scenes,
        })
    }
}

/// Harry Options
#[derive(Debug, Clone)]
pub struct HarryAppOptions {
    /// Configuration for each display connected to the application.
    pub displays: Vec<DisplayConfig>,
    /// The document id harry will load for all displays.
    pub document_id: String,
    /// The document id harry will load for all displays as a splash and swap it to the main document after rendering the first frame.
    pub splash_document_id: Option<String>,
    /// Specifies the chimes config file location.
    pub chimes_config_file_path: String,
    /// Specifies the camera config file location.
    pub camera_config_file_path: String,
    /// Specifies the RPC server address.
    pub rpc_server_addresses: Vec<SocketAddr>,
    /// Specifies the path to directory containing Locales.
    pub locales_path: String,
    /// Specifies the path to directory containing fonts.
    pub fonts_path: String,
    /// Optional: A list of input devices to use. If not specified, the application will try to
    /// use all input devices.
    pub input_devices: Option<Vec<InputDeviceConfig>>,
    /// Optional path to the ADAS Visualization assets directory.
    pub adas_viz_path: Option<String>,
    /// Optional configuration for external render scenes.
    pub external_scenes: Option<Vec<ExternalSceneConfig>>,
}

/// Configuration for an external scene.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ExternalSceneConfig {
    /// The ID / tag of the external scene (e.g. "#cluster/ego-car")
    pub id: String,
    /// The expected maximum width of the scene
    pub width: u32,
    /// The expected maximum height of the scene
    pub height: u32,
}

/// Contains configuration for a display.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DisplayConfig {
    /// The ID of the display.
    pub id: u32,
    /// Parameters to identify a specific display (platform-specific).
    #[serde(default)]
    pub display_params: HashMap<String, String>,
    /// The width of the display in device pixels.
    pub width: u32,
    /// The height of the display in device pixels.
    pub height: u32,
    /// Dots Per Inch for the display.
    pub dpi: f32,
    /// The root node id for this display
    pub root_node_id: Option<String>,
}

/// Contains configuration for an input device.
#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct InputDeviceConfig {
    /// The ID of the display.
    pub display_id: u32,
    /// The path to the input device.
    pub path: String,
}

/// Tries to load the application config file from the given path.
///
/// The resource path is used for feature-based overrides.
pub fn find_configuration(
    config_path: &str,
    resource_path: &str,
) -> Result<HarryAppOptions, Error> {
    load_configuration(config_path, resource_path).map(|options| {
        info!("Using configuration file at {}", config_path);
        options.try_into().map_err(|e| Error::Msg(format!("Error parsing config file: {:?}", e)))
    })?
}

/// Loads the configuration for the app.
fn load_configuration(path: &str, _resource_path: &str) -> Result<HarryAppOptionsJson, Error> {
    let file = File::open(path)
        .map_err(|e| Error::Msg(format!("Error reading file: {}. Err: {:?}", path, e)))?;

    let mut _result: Result<HarryAppOptionsJson, Error> =
        serde_json::from_reader(BufReader::new(&file))
            .map_err(|e| Error::Msg(format!("Error parsing file: {:?}. Err: {:?}", path, &e)));

    #[cfg(feature = "use-emulated-camera")]
    {
        // Override the camera configuration file if we're using an emulated camera.
        if let Ok(json) = &mut _result {
            json.camera_config_file_path =
                format!("{}/common/config/harry-camera-config-emulated.json", _resource_path);
        }
    }

    _result
}

/// Contains configuration for a chime.
#[derive(Serialize, Deserialize)]
pub struct ChimeConfig {
    /// The ID of the chime.
    pub id: String,
    /// The path to the chime's audio file.
    pub path: String,
    /// Whether to lazy load the chime.
    pub lazy_load: bool,
    overrun_behavior: String, // Deprecated field, TODO: Remove this as soon as it's removed from configs.
}

/// Contains a list of chimes.
#[derive(Serialize, Deserialize)]
pub struct ChimeConfigFile {
    /// A list of chimes.
    pub chimes: Vec<ChimeConfig>,
}

/// Loads the chime config file
pub fn load_chime_config(options: &HarryAppOptions) -> Result<ChimeConfigFile, Error> {
    info!("Loading chimes config from {}", options.chimes_config_file_path);
    let json_string: String = fs::read_to_string(options.chimes_config_file_path.as_str())?;
    let chime_config: ChimeConfigFile = serde_json::from_str(json_string.as_str())?;
    Ok(chime_config)
}

#[derive(Serialize, Deserialize, Debug)]
struct CameraConfig {
    id: String,
    pos: String,
}

/// Contains a list of cameras.
#[derive(Serialize, Deserialize)]
pub struct CameraConfigFile {
    cameras: Vec<CameraConfig>,
}

impl CameraConfigFile {
    /// Loads the camera config file.
    pub fn load_camera_config(
        _options: &HarryAppOptions,
    ) -> Result<HashMap<String, String>, Error> {
        #[cfg(any(not(target_os = "linux"), feature = "use-emulated-camera"))]
        {
            info!("Loading cameras config from {}", _options.camera_config_file_path);
            let json_string: String =
                fs::read_to_string(_options.camera_config_file_path.as_str())?;
            let camera_config: CameraConfigFile = serde_json::from_str(json_string.as_str())?;
            Ok(camera_config
                .cameras
                .iter()
                .map(|c| (c.pos.clone(), c.id.clone()))
                .collect::<HashMap<_, _>>())
        }
        #[cfg(all(target_os = "linux", not(feature = "use-emulated-camera")))]
        Err(Error::Msg("Loading camera config is not supported".to_string()))
    }
}
