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

use har_platform_api::i18n::locale::Locale;

/// In Android, the default locale is provided without any qualifier in the resource directory
/// The Android default is translated into this default file name in Harry.
pub const DEFAULT_LOCALE_FILE_NAME: &str = "default.protobuf";

/// Returns expected file name for locale resource files of a given locale.
pub fn to_file_name(locale: &Locale) -> Option<String> {
    match locale {
        Locale::DesignDefault => None,
        Locale::Default => Some(DEFAULT_LOCALE_FILE_NAME.to_string()),
        Locale::LocaleString(locale) => Some(format!("{}.protobuf", locale)),
    }
}

/// Returns the Locale based on the provided locale file name.
pub fn to_locale(file_name: impl Into<String>) -> Locale {
    let file_name_string = file_name.into();
    if file_name_string.as_str() == DEFAULT_LOCALE_FILE_NAME {
        return Locale::Default;
    }
    Locale::LocaleString(file_name_string.replace(".protobuf", ""))
}
