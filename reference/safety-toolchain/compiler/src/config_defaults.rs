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

/// The path to the application's resource files.
#[cfg(target_os = "linux")]
pub const RESOURCE_PATH: &str = "service/harry-prebuilt/data/assets";
pub const PLATFORM_NAME: &str = if cfg!(target_os = "linux") { "linux" } else { "sdv" };
/// The path to the Figma documents.
#[cfg(target_os = "linux")]
pub const DOCUMENTS_PATH: &str = "service/harry-prebuilt/data/assets/common/figma";
/// The path to the fonts.
#[cfg(target_os = "linux")]
pub const FONTS_PATH: &str = "service/harry-prebuilt/data/assets/common/localization/fonts";

/// The path to the application's resource files.
#[cfg(target_os = "android")]
pub const RESOURCE_PATH: &str = "/data/com.google.sdv.display_safety.har/assets/";
/// The path to the Figma documents.
#[cfg(target_os = "android")]
pub const DOCUMENTS_PATH: &str = "/data/com.google.sdv.display_safety.har/assets/common/figma";
/// The path to the fonts.
#[cfg(target_os = "android")]
pub const FONTS_PATH: &str =
    "/data/com.google.sdv.display_safety.har/assets/common/localization/fonts";

/// Dynamically resolves the resource path, applying a host-friendly fallback if running from cargo tests.
pub fn get_resource_path() -> String {
    if std::path::Path::new(RESOURCE_PATH).exists() {
        RESOURCE_PATH.to_string()
    } else if std::path::Path::new(&format!("../../../{}", RESOURCE_PATH)).exists() {
        format!("../../../{}", RESOURCE_PATH)
    } else {
        format!("../../{}", RESOURCE_PATH)
    }
}

/// Provides the default config file path
pub fn default_config_path() -> String {
    format!("{}/{}/config/harry-config.json", get_resource_path(), PLATFORM_NAME)
}
