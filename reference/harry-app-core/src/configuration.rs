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
use log::{info, warn};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::fs::File;
use std::io::BufReader;
use std::net::SocketAddr;

/// The default number of frames we can render ahead in the budget.
pub const DEFAULT_RENDER_AHEAD_BUDGET: usize = 2;
/// The default maximum memory capacity of the render budget memory allocator per token in KB.
pub const DEFAULT_RENDER_BUDGET_MEMORY_KB: usize = 65536;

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
    /// Optional document name for the main document.
    #[serde(default)]
    pub document_name: Option<String>,
    /// Optional document ID to be loaded as a splash screen before the main document.
    #[serde(default)]
    pub splash_document_id: Option<String>,
    /// Optional document name for the splash document.
    #[serde(default)]
    pub splash_document_name: Option<String>,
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
    /// Optional flag to enable the internal vehicle simulation loop.
    #[serde(default)]
    pub enable_internal_simulation: Option<bool>,
    /// Optional: The path to the virtio-console (HVC) device for guest-to-host event publishing.
    #[serde(default)]
    pub host_console: Option<String>,
    /// Optional: Path to the base configuration file.
    #[serde(default)]
    pub base_config_path: Option<String>,
    /// Optional: maximum memory capacity of the render budget memory allocator per token in KB.
    #[serde(default)]
    pub render_budget_memory_kb: Option<usize>,
    /// Optional: render ahead budget size (defaults to 2).
    #[serde(default)]
    pub render_ahead_budget: Option<usize>,
    /// Optional: Path to the resources directory.
    #[serde(default)]
    pub res_base_dir: Option<String>,
}

impl TryInto<HarryAppOptions> for HarryAppOptionsJson {
    type Error = &'static str;

    fn try_into(self) -> Result<HarryAppOptions, Self::Error> {
        let mut used_fallback = false;
        let render_ahead_budget = self.render_ahead_budget.unwrap_or_else(|| {
            used_fallback = true;
            DEFAULT_RENDER_AHEAD_BUDGET
        });
        let render_budget_memory_kb = self.render_budget_memory_kb.unwrap_or_else(|| {
            used_fallback = true;
            DEFAULT_RENDER_BUDGET_MEMORY_KB
        });

        if used_fallback {
            warn!(
                "Using fallback render budget configuration: \
                 render_ahead_budget={}, \
                 render_budget_memory_kb={}",
                render_ahead_budget, render_budget_memory_kb
            );
        }

        Ok(HarryAppOptions {
            displays: if !self.displays.is_empty() {
                self.displays
            } else {
                return Err("Missing displays: 'displays'");
            },
            document_id: self.document_id,
            // Optional
            document_name: self.document_name,
            // Optional
            splash_document_id: self.splash_document_id,
            // Optional
            splash_document_name: self.splash_document_name,
            chimes_config_file_path: self.chimes_config_file_path,
            camera_config_file_path: self.camera_config_file_path,
            locales_path: self.locales_path,
            fonts_path: self.fonts_path,
            // Optional
            input_devices: self.input_devices,
            rpc_server_addresses: self.rpc_server_addresses,
            // Optional
            adas_viz_path: self.adas_viz_path,
            // Optional
            external_scenes: self.external_scenes,
            // Optional
            enable_internal_simulation: self.enable_internal_simulation.unwrap_or(false),
            // Optional
            host_console: self.host_console,
            render_ahead_budget,
            render_budget_memory_kb,
            // Optional
            res_base_dir: self.res_base_dir.unwrap_or_default(),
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
    /// The document name for the main document.
    pub document_name: Option<String>,
    /// The document id harry will load for all displays as a splash and swap it to the main document after rendering the first frame.
    pub splash_document_id: Option<String>,
    /// The document name for the splash document.
    pub splash_document_name: Option<String>,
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
    /// Whether to run the internal mock simulation for vehicle data.
    pub enable_internal_simulation: bool,
    /// Optional: The path to the virtio-console (HVC) device for guest-to-host event publishing.
    pub host_console: Option<String>,
    /// Maximum memory capacity of the render budget memory allocator per token in KB.
    pub render_budget_memory_kb: usize,
    /// Size of the render ahead budget.
    pub render_ahead_budget: usize,
    /// Path to the resources directory.
    pub res_base_dir: String,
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
    /// Optional: The window name on QNX host corresponding to this display.
    #[serde(default)]
    pub qnx_window_name: Option<String>,
    /// Optional: The display name.
    #[serde(default)]
    pub name: Option<String>,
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
    resource_path_override: Option<&str>,
) -> Result<HarryAppOptions, Error> {
    load_configuration(config_path, resource_path_override).map(|options| {
        options.try_into().map_err(|e| Error::Msg(format!("Error parsing config file: {:?}", e)))
    })?
}

/// Loads the configuration for the app.
fn load_configuration(
    path: &str,
    resource_path_override: Option<&str>,
) -> Result<HarryAppOptionsJson, Error> {
    let mut config_value = load_json_with_overrides(path, resource_path_override)?;

    // Determine the base resource directory with the following priority:
    // 1. Explicit override provided by caller/CLI (--res-base-dir).
    // 2. Value specified in the JSON configuration (including merged base configs).
    // 3. Fallback to the parent directory of the configuration file.
    let res_base_dir_from_config = config_value
        .as_object()
        .and_then(|obj| obj.get("res_base_dir"))
        .and_then(|v| v.as_str())
        .filter(|s| !s.is_empty())
        .map(|s| s.to_string());

    let res_base_dir = match (resource_path_override, res_base_dir_from_config) {
        (Some(override_path), _) => override_path.to_string(),
        (None, Some(config_dir)) => config_dir,
        (None, None) => {
            std::path::Path::new(path).parent().and_then(|p| p.to_str()).unwrap_or("").to_string()
        }
    };

    info!("Configuration path: '{}', Resource directory: '{}'", path, res_base_dir);

    if let Some(obj) = config_value.as_object_mut() {
        // Helper to resolve relative asset paths against the calculated base directory.
        let resolve_path = |val: &mut serde_json::Value| {
            if let Some(s) = val.as_str() {
                let p = std::path::Path::new(s);
                if p.is_relative() {
                    let resolved = std::path::Path::new(&res_base_dir).join(p);
                    *val = serde_json::Value::String(resolved.to_string_lossy().into_owned());
                }
            }
        };

        if let Some(val) = obj.get_mut("camera_config_file_path") {
            resolve_path(val);
        }
        if let Some(val) = obj.get_mut("chimes_config_file_path") {
            resolve_path(val);
        }
        if let Some(val) = obj.get_mut("locales_path") {
            resolve_path(val);
        }
        if let Some(val) = obj.get_mut("fonts_path") {
            resolve_path(val);
        }
        if let Some(val) = obj.get_mut("adas_viz_path") {
            resolve_path(val);
        }
        if let Some(val) = obj.get_mut("res_base_dir") {
            resolve_path(val);
        } else {
            obj.insert("res_base_dir".to_string(), serde_json::Value::String(res_base_dir.clone()));
        }
    }

    #[cfg(feature = "use-emulated-camera")]
    {
        // Override the camera configuration file if we're using an emulated camera.
        if let Some(obj) = config_value.as_object_mut() {
            obj.insert(
                "camera_config_file_path".to_string(),
                serde_json::Value::String(format!(
                    "{}/common/config/harry-camera-config-emulated.json",
                    res_base_dir
                )),
            );
        }
    }

    let result: HarryAppOptionsJson = serde_json::from_value(config_value)
        .map_err(|e| Error::Msg(format!("Error parsing configuration from value: {:?}", e)))?;

    Ok(result)
}

fn load_json_with_overrides(
    path: &str,
    resource_path_override: Option<&str>,
) -> Result<serde_json::Value, Error> {
    let mut chain = Vec::new();
    load_json_recursive(path, resource_path_override, &mut chain)
}

fn load_json_recursive(
    path: &str,
    resource_path_override: Option<&str>,
    chain: &mut Vec<std::path::PathBuf>,
) -> Result<serde_json::Value, Error> {
    let canonical_path =
        std::fs::canonicalize(path).unwrap_or_else(|_| std::path::PathBuf::from(path));

    if chain.contains(&canonical_path) {
        return Err(Error::Msg(format!(
            "Circular dependency detected in config loading chain: {:?} -> {:?}",
            chain, canonical_path
        )));
    }

    if chain.len() >= 5 {
        return Err(Error::Msg(format!(
            "Recursion limit (5) exceeded in config loading chain: {:?} -> {:?}",
            chain, canonical_path
        )));
    }

    chain.push(canonical_path.clone());

    let file = File::open(&canonical_path).map_err(|e| {
        Error::Msg(format!("Error reading file: {:?}. Err: {:?}", canonical_path, e))
    })?;
    let mut current_val: serde_json::Value = serde_json::from_reader(BufReader::new(&file))
        .map_err(|e| {
            Error::Msg(format!("Error parsing file: {:?}. Err: {:?}", canonical_path, e))
        })?;

    let base_config_path_opt = current_val
        .as_object()
        .and_then(|obj| obj.get("base_config_path"))
        .and_then(|val| val.as_str())
        .map(|s| s.to_string());

    if let Some(base_config_path) = base_config_path_opt {
        let parent_dir = canonical_path.parent().ok_or_else(|| {
            Error::Msg(format!("Failed to get parent directory of {:?}", canonical_path))
        })?;
        let base_path = std::path::Path::new(&base_config_path);
        // Base config resolution rules:
        // - Paths starting with '.' are relative to the current configuration's directory.
        // - Other relative paths resolve against resource_path (if provided) or current directory.
        // - Absolute paths are preserved as-is.
        let resolved_base_path = if base_path.is_relative() {
            if base_config_path.starts_with('.') {
                parent_dir.join(base_path)
            } else if let Some(res_path) = resource_path_override {
                std::path::Path::new(res_path).join(base_path)
            } else {
                parent_dir.join(base_path)
            }
        } else {
            base_path.to_path_buf()
        };

        let resolved_base_path_str = resolved_base_path.to_str().ok_or_else(|| {
            Error::Msg(format!("Invalid path string for {:?}", resolved_base_path))
        })?;

        let mut base_val =
            load_json_recursive(resolved_base_path_str, resource_path_override, chain)?;
        merge_json_objects(&mut base_val, &mut current_val);
    }

    chain.pop();
    Ok(current_val)
}

fn merge_json_objects(base: &mut serde_json::Value, current: &mut serde_json::Value) {
    if let (Some(base_obj), Some(current_obj)) = (base.as_object_mut(), current.as_object_mut()) {
        for (key, value) in base_obj.iter_mut() {
            if !current_obj.contains_key(key) {
                current_obj.insert(key.clone(), value.take());
            }
        }
    }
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
    let mut chime_config: ChimeConfigFile = serde_json::from_str(json_string.as_str())?;

    for chime in &mut chime_config.chimes {
        let p = std::path::Path::new(&chime.path);
        if p.is_relative() {
            let resolved = std::path::Path::new(&options.res_base_dir).join(p);
            chime.path = resolved.to_string_lossy().into_owned();
        }
    }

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

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs::File;
    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_merge_json_objects() {
        let mut base = serde_json::json!({
            "document_id": "base_doc.dcf",
            "splash_document_id": "splash.dcf",
            "locales_path": "locales",
            "displays": [
                { "id": 1, "width": 100 }
            ]
        });
        let mut current = serde_json::json!({
            "document_id": "current_doc.dcf",
            "rpc_server_addresses": ["127.0.0.1:8080"]
        });

        merge_json_objects(&mut base, &mut current);

        assert_eq!(current["document_id"], "current_doc.dcf");
        assert_eq!(current["splash_document_id"], "splash.dcf");
        assert_eq!(current["locales_path"], "locales");
        assert_eq!(current["rpc_server_addresses"][0], "127.0.0.1:8080");
        assert_eq!(current["displays"][0]["id"], 1);
    }

    #[test]
    fn test_load_json_with_overrides_basic() {
        let dir = tempdir().unwrap();
        let base_path = dir.path().join("base.json");
        let current_path = dir.path().join("current.json");

        let mut base_file = File::create(&base_path).unwrap();
        writeln!(
            base_file,
            r#"{{
                "displays": [],
                "document_id": "base_doc.dcf",
                "chimes_config_file_path": "chimes",
                "camera_config_file_path": "camera",
                "rpc_server_addresses": ["0.0.0.0:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts"
            }}"#
        )
        .unwrap();

        let mut current_file = File::create(&current_path).unwrap();
        writeln!(
            current_file,
            r#"{{
                "base_config_path": "base.json",
                "document_id": "overridden_doc.dcf"
            }}"#
        )
        .unwrap();

        let loaded_val =
            load_json_with_overrides(current_path.to_str().unwrap(), dir.path().to_str()).unwrap();
        let loaded: HarryAppOptionsJson = serde_json::from_value(loaded_val).unwrap();

        assert_eq!(loaded.document_id, "overridden_doc.dcf");
        assert_eq!(loaded.locales_path, "locales");
        assert_eq!(loaded.fonts_path, "fonts");
        assert_eq!(loaded.chimes_config_file_path, "chimes");
        assert_eq!(loaded.camera_config_file_path, "camera");
    }

    #[test]
    fn test_load_json_with_overrides_recursive() {
        let dir = tempdir().unwrap();
        let grand_base_path = dir.path().join("grand_base.json");
        let base_path = dir.path().join("base.json");
        let current_path = dir.path().join("current.json");

        let mut gb_file = File::create(&grand_base_path).unwrap();
        writeln!(
            gb_file,
            r#"{{
                "displays": [],
                "document_id": "grand_base_doc.dcf",
                "chimes_config_file_path": "chimes",
                "camera_config_file_path": "camera",
                "rpc_server_addresses": ["0.0.0.0:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts"
            }}"#
        )
        .unwrap();

        let mut base_file = File::create(&base_path).unwrap();
        writeln!(
            base_file,
            r#"{{
                "base_config_path": "grand_base.json",
                "document_id": "base_doc.dcf",
                "locales_path": "overridden_locales"
            }}"#
        )
        .unwrap();

        let mut current_file = File::create(&current_path).unwrap();
        writeln!(
            current_file,
            r#"{{
                "base_config_path": "base.json",
                "document_id": "current_doc.dcf"
            }}"#
        )
        .unwrap();

        let loaded_val =
            load_json_with_overrides(current_path.to_str().unwrap(), dir.path().to_str()).unwrap();
        let loaded: HarryAppOptionsJson = serde_json::from_value(loaded_val).unwrap();

        assert_eq!(loaded.document_id, "current_doc.dcf");
        assert_eq!(loaded.locales_path, "overridden_locales");
        assert_eq!(loaded.fonts_path, "fonts");
    }

    #[test]
    fn test_load_json_with_overrides_circular() {
        let dir = tempdir().unwrap();
        let path_a = dir.path().join("a.json");
        let path_b = dir.path().join("b.json");

        let mut file_a = File::create(&path_a).unwrap();
        writeln!(
            file_a,
            r#"{{
                "base_config_path": "b.json",
                "document_id": "doc_a"
            }}"#
        )
        .unwrap();

        let mut file_b = File::create(&path_b).unwrap();
        writeln!(
            file_b,
            r#"{{
                "base_config_path": "a.json",
                "document_id": "doc_b"
            }}"#
        )
        .unwrap();

        let err =
            load_json_with_overrides(path_a.to_str().unwrap(), dir.path().to_str()).unwrap_err();
        let err_msg = format!("{:?}", err);
        assert!(err_msg.contains("Circular dependency detected"));
    }

    #[test]
    fn test_load_json_with_overrides_recursion_limit() {
        let dir = tempdir().unwrap();

        for i in 1..=6 {
            let file_path = dir.path().join(format!("f{}.json", i));
            let mut file = File::create(&file_path).unwrap();
            if i < 6 {
                writeln!(
                    file,
                    r#"{{
                        "base_config_path": "f{}.json",
                        "document_id": "doc_{}"
                    }}"#,
                    i + 1,
                    i
                )
                .unwrap();
            } else {
                writeln!(
                    file,
                    r#"{{
                        "document_id": "doc_6",
                        "displays": [],
                        "chimes_config_file_path": "chimes",
                        "camera_config_file_path": "camera",
                        "rpc_server_addresses": ["0.0.0.0:50051"],
                        "locales_path": "locales",
                        "fonts_path": "fonts"
                    }}"#
                )
                .unwrap();
            }
        }

        let first_file = dir.path().join("f1.json");
        let err = load_json_with_overrides(first_file.to_str().unwrap(), dir.path().to_str())
            .unwrap_err();
        let err_msg = format!("{:?}", err);
        assert!(err_msg.contains("Recursion limit (5) exceeded"));
    }

    #[test]
    fn test_load_all_production_configs() {
        let base_dir = if std::path::Path::new("../../service/harry-prebuilt/data/assets").exists()
        {
            std::path::PathBuf::from("../../service/harry-prebuilt/data/assets")
        } else {
            std::env::current_exe()
                .ok()
                .and_then(|p| p.parent().map(|p| p.to_path_buf()))
                .unwrap_or_else(|| std::path::PathBuf::from("."))
        };

        let configs = [
            "sdv/config/cluster_display/harry-config.json",
            "sdv/config/cluster_display_arm64/harry-config.json",
            "sdv/config/cluster_display_prebuilt/harry-config.json",
            "sdv/config/single_display_arm64/harry-config.json",
            "sdv/config/single_display_cf/harry-config.json",
            "linux/config/harry-config.json",
        ];

        for path in configs {
            let resolved_path = base_dir.join(path).to_string_lossy().to_string();
            let loaded_val = load_json_with_overrides(&resolved_path, base_dir.to_str())
                .unwrap_or_else(|e| {
                    panic!(
                        "Failed to load config at {} (resolved: {}): {:?}",
                        path, resolved_path, e
                    );
                });
            let loaded: HarryAppOptionsJson =
                serde_json::from_value(loaded_val).unwrap_or_else(|e| {
                    panic!(
                        "Failed to parse config at {} (resolved: {}): {:?}",
                        path, resolved_path, e
                    );
                });

            // Verify a shared setting loaded from base-config.json
            assert_eq!(loaded.splash_document_id.as_deref(), Some("splash.dcf"));
            assert_eq!(loaded.rpc_server_addresses.len(), 2);
            assert_eq!(loaded.render_ahead_budget, Some(2));
            assert_eq!(loaded.render_budget_memory_kb, Some(65536));

            if path.contains("single_display") {
                assert_eq!(loaded.document_id, "single_display.dcf");
            } else {
                assert_eq!(loaded.document_id, "cluster_main.dcf");
            }

            if path.contains("sdv/") {
                assert_eq!(loaded.locales_path, "common/localization/locales");
                assert_eq!(loaded.fonts_path, "common/localization/fonts");
                assert_eq!(loaded.chimes_config_file_path, "sdv/config/harry-chimes-config.json");
                assert_eq!(
                    loaded.camera_config_file_path,
                    "sdv/config/harry-camera-config-android.json"
                );
            } else {
                assert_eq!(loaded.locales_path, "common/localization/locales");
                assert_eq!(loaded.fonts_path, "common/localization/fonts");
                assert_eq!(loaded.chimes_config_file_path, "linux/config/harry-chimes-config.json");
                assert_eq!(
                    loaded.camera_config_file_path,
                    "linux/config/harry-camera-config-linux.json"
                );
            }
        }
    }

    #[test]
    fn test_res_base_dir_fallback_hierarchy() {
        let dir = tempdir().unwrap();
        let config_path = dir.path().join("config.json");
        let mut file = File::create(&config_path).unwrap();
        writeln!(
            file,
            r#"{{
                "displays": [{{"id": 1, "width": 1920, "height": 720, "dpi": 160.0}}],
                "document_id": "test_doc.dcf",
                "chimes_config_file_path": "config/chimes.json",
                "camera_config_file_path": "config/camera.json",
                "rpc_server_addresses": ["127.0.0.1:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts"
            }}"#
        )
        .unwrap();

        // Tier 1: Explicit CLI / caller override
        let options_override =
            find_configuration(config_path.to_str().unwrap(), Some("/custom/override/assets"))
                .unwrap();
        assert_eq!(options_override.res_base_dir, "/custom/override/assets");
        assert_eq!(options_override.locales_path, "/custom/override/assets/locales");
        assert_eq!(options_override.fonts_path, "/custom/override/assets/fonts");
        assert_eq!(
            options_override.chimes_config_file_path,
            "/custom/override/assets/config/chimes.json"
        );

        // Tier 3: Parent directory fallback when override is None and JSON
        // does not specify res_base_dir.
        let options_parent = find_configuration(config_path.to_str().unwrap(), None).unwrap();
        let expected_parent = dir.path().to_str().unwrap();
        assert_eq!(options_parent.res_base_dir, expected_parent);
        assert_eq!(options_parent.locales_path, format!("{}/locales", expected_parent));

        // Tier 2: JSON defines res_base_dir explicitly
        let config_with_res = dir.path().join("config_with_res.json");
        let mut file_res = File::create(&config_with_res).unwrap();
        writeln!(
            file_res,
            r#"{{
                "displays": [{{"id": 1, "width": 1920, "height": 720, "dpi": 160.0}}],
                "document_id": "test_doc.dcf",
                "chimes_config_file_path": "config/chimes.json",
                "camera_config_file_path": "config/camera.json",
                "rpc_server_addresses": ["127.0.0.1:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts",
                "res_base_dir": "/explicit/json/assets"
            }}"#
        )
        .unwrap();

        let options_json = find_configuration(config_with_res.to_str().unwrap(), None).unwrap();
        assert_eq!(options_json.res_base_dir, "/explicit/json/assets");
        assert_eq!(options_json.locales_path, "/explicit/json/assets/locales");
    }

    #[test]
    fn test_base_config_resolution_rules() {
        let dir = tempdir().unwrap();
        let nested_dir = dir.path().join("nested");
        fs::create_dir_all(&nested_dir).unwrap();

        // 1. Sibling base config in same folder as child
        let sibling_base_path = nested_dir.join("sibling_base.json");
        let mut f_sibling = File::create(&sibling_base_path).unwrap();
        writeln!(
            f_sibling,
            r#"{{
                "displays": [{{"id": 1, "width": 100, "height": 100, "dpi": 100.0}}],
                "chimes_config_file_path": "chimes.json",
                "camera_config_file_path": "camera.json",
                "rpc_server_addresses": ["127.0.0.1:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts"
            }}"#
        )
        .unwrap();

        // Child referencing sibling with leading '.'
        let child_dot_path = nested_dir.join("child_dot.json");
        let mut f_child_dot = File::create(&child_dot_path).unwrap();
        writeln!(
            f_child_dot,
            r#"{{
                "base_config_path": "./sibling_base.json",
                "document_id": "child_dot_doc.dcf"
            }}"#
        )
        .unwrap();

        let loaded_dot =
            find_configuration(child_dot_path.to_str().unwrap(), Some("/some/other/res")).unwrap();
        assert_eq!(loaded_dot.document_id, "child_dot_doc.dcf");
        assert_eq!(loaded_dot.locales_path, "/some/other/res/locales");

        // 2. Base config in resource_path_override root
        let res_dir = dir.path().join("res_root");
        let res_config_dir = res_dir.join("common/config");
        fs::create_dir_all(&res_config_dir).unwrap();
        let common_base_path = res_config_dir.join("base-config.json");
        let mut f_common = File::create(&common_base_path).unwrap();
        writeln!(
            f_common,
            r#"{{
                "displays": [{{"id": 2, "width": 200, "height": 200, "dpi": 100.0}}],
                "chimes_config_file_path": "chimes.json",
                "camera_config_file_path": "camera.json",
                "rpc_server_addresses": ["127.0.0.1:50052"],
                "locales_path": "common_locales",
                "fonts_path": "common_fonts"
            }}"#
        )
        .unwrap();

        let child_res_path = dir.path().join("child_res.json");
        let mut f_child_res = File::create(&child_res_path).unwrap();
        writeln!(
            f_child_res,
            r#"{{
                "base_config_path": "common/config/base-config.json",
                "document_id": "child_res_doc.dcf"
            }}"#
        )
        .unwrap();

        let loaded_res =
            find_configuration(child_res_path.to_str().unwrap(), res_dir.to_str()).unwrap();
        assert_eq!(loaded_res.document_id, "child_res_doc.dcf");
        assert_eq!(
            loaded_res.locales_path,
            format!("{}/common_locales", res_dir.to_str().unwrap())
        );
    }

    #[test]
    fn test_load_chime_config_relative_vs_absolute_paths() {
        let dir = tempdir().unwrap();
        let chime_path = dir.path().join("chimes.json");
        let mut file = File::create(&chime_path).unwrap();
        writeln!(
            file,
            r#"{{
                "chimes": [
                    {{
                        "id": "rel_chime",
                        "path": "common/audio/alert.wav",
                        "lazy_load": false,
                        "overrun_behavior": "ABORT"
                    }},
                    {{
                        "id": "abs_chime",
                        "path": "/etc/system/audio/beep.wav",
                        "lazy_load": true,
                        "overrun_behavior": "RESUME_WHEN_AVAILABLE"
                    }}
                ]
            }}"#
        )
        .unwrap();

        let options = HarryAppOptions {
            displays: vec![],
            document_id: "doc.dcf".to_string(),
            document_name: None,
            splash_document_id: None,
            splash_document_name: None,
            chimes_config_file_path: chime_path.to_str().unwrap().to_string(),
            camera_config_file_path: "camera.json".to_string(),
            rpc_server_addresses: vec![],
            locales_path: "locales".to_string(),
            fonts_path: "fonts".to_string(),
            input_devices: None,
            adas_viz_path: None,
            external_scenes: None,
            enable_internal_simulation: false,
            host_console: None,
            render_budget_memory_kb: 65536,
            render_ahead_budget: 2,
            res_base_dir: "/base/assets".to_string(),
        };

        let chimes = load_chime_config(&options).unwrap();
        assert_eq!(chimes.chimes[0].path, "/base/assets/common/audio/alert.wav");
        assert_eq!(chimes.chimes[1].path, "/etc/system/audio/beep.wav");
    }

    #[test]
    fn test_res_base_dir_inheritance_from_base_config() {
        let dir = tempdir().unwrap();
        let base_path = dir.path().join("base_with_res.json");
        let child_path = dir.path().join("child.json");

        let mut f_base = File::create(&base_path).unwrap();
        writeln!(
            f_base,
            r#"{{
                "displays": [{{"id": 1, "width": 100, "height": 100, "dpi": 100.0}}],
                "chimes_config_file_path": "chimes.json",
                "camera_config_file_path": "camera.json",
                "rpc_server_addresses": ["127.0.0.1:50051"],
                "locales_path": "locales",
                "fonts_path": "fonts",
                "res_base_dir": "/inherited/base/assets"
            }}"#
        )
        .unwrap();

        let mut f_child = File::create(&child_path).unwrap();
        writeln!(
            f_child,
            r#"{{
                "base_config_path": "./base_with_res.json",
                "document_id": "child_doc.dcf"
            }}"#
        )
        .unwrap();

        let loaded = find_configuration(child_path.to_str().unwrap(), None).unwrap();
        assert_eq!(loaded.res_base_dir, "/inherited/base/assets");
        assert_eq!(loaded.locales_path, "/inherited/base/assets/locales");
        assert_eq!(loaded.fonts_path, "/inherited/base/assets/fonts");
    }
}
