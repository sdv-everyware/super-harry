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

mod implementation;

use driverui_utils::android_resource_qualifiers::ResourceQualifierParser;
use har_platform_api::i18n::locale::Locale;
use harry_app_i18n::locale_files::to_file_name;
use implementation::transfer_localizations;
use log::debug;
use log::info;
use simple_logger::SimpleLogger;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

mod driverui_utils;

/// DriverUI resources dir relative to repository root
const DRIVERUI_RESOURCES_PATH: &str = "driverui/driverui/src/main/res";
/// DriverUI resources dir relative to repository root
const LANGUAGE_PROTO_OUT_PATH: &str = "assets/common/localization/locales";

/// Only considers resource directories which are prefixed with this prefix.
const LOCALE_DIR_PREFIX: &str = "values-";
/// Looks for this file name in resource directories.
const TRANSLATIONS_FILE_NAME: &str = "strings.xml";

/// Transfers all locales (strings.xml resource files) from DriverUI to harry-app.
fn main() {
    SimpleLogger::new().with_level(log::LevelFilter::Debug).env().init().unwrap();

    let repository_root = get_git_repo_root();
    let language_assets_out = repository_root.join(LANGUAGE_PROTO_OUT_PATH);
    fs::create_dir_all(&language_assets_out)
        .unwrap_or_else(|_| panic!("Failed to create output directory {:?}", language_assets_out));

    let driverui_resources_dir = repository_root.join(DRIVERUI_RESOURCES_PATH);
    let resource_directories = fs::read_dir(&driverui_resources_dir).unwrap_or_else(|_| {
        panic!("Error reading resource directories {:?}", driverui_resources_dir)
    });

    let default_locale_file = driverui_resources_dir.join("values").join(TRANSLATIONS_FILE_NAME);
    if !default_locale_file.exists() {
        panic!("Unable to find default locale file {:?}", default_locale_file);
    }
    let default_locale_protobuf = language_assets_out
        .join(to_file_name(&Locale::Default).expect("Failed to get file name for default locale"));

    transfer_localizations(&default_locale_file, &default_locale_protobuf)
        .unwrap_or_else(|_| panic!("Failed to transfer locale file {:?}", &default_locale_file));
    info!("[SUCCESS] default locale {:?}\n=> {:?}", &default_locale_file, &default_locale_protobuf);
    let resource_qualifier_parser = ResourceQualifierParser::new()
        .expect("Error creating parser for android resource qualifiers");

    for resource_dir_result in resource_directories {
        let resource_dir = resource_dir_result.unwrap();
        let resource_dir_name = resource_dir.file_name().into_string().unwrap();

        if !resource_dir_name.starts_with(LOCALE_DIR_PREFIX) {
            debug!(
                "[SKIPPED] {:?} as it does not start with {}",
                &resource_dir_name, LOCALE_DIR_PREFIX
            );
            continue;
        }
        let locale_file_path = resource_dir.path().join(TRANSLATIONS_FILE_NAME);
        if !locale_file_path.exists() {
            debug!(
                "[SKIPPED] {:?} for locales as it does not contain translations file {:?}",
                &resource_dir_name, locale_file_path
            );
            continue;
        }
        let locale = resource_qualifier_parser
            .resource_qualifier_to_locale(&resource_dir_name.replace(LOCALE_DIR_PREFIX, ""));
        let locale_file_output_path = language_assets_out.join(
            to_file_name(&locale)
                .unwrap_or_else(|| panic!("Failed to get file name for locale {:?}", &locale)),
        );
        transfer_localizations(&locale_file_path, &locale_file_output_path).unwrap_or_else(|_| {
            panic!("Failed to transfer localization file for {:?}", &locale_file_path)
        });
        info!("[SUCCESS] {:?}\n=> {:?}", &locale_file_path, &locale_file_output_path);
    }
}

/// Returns the path to the local repo root.
fn get_git_repo_root() -> PathBuf {
    PathBuf::from(
        String::from_utf8(
            Command::new("git")
                .arg("rev-parse")
                .arg("--show-toplevel")
                .output()
                .expect("Failed to find where display-safety git repo is checked out")
                .stdout,
        )
        .expect("Failed to find where display-safety git repo is checked out")
        .trim(),
    )
}
