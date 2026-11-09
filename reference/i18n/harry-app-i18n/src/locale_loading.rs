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

use crate::localized_content_provider::LocalizedElement;
use crate::localized_content_provider::LocalizedResources;
use har_platform_api::error::Error;
use i18n_protos::locale_resources::Resources;
use i18n_protos::serialization;
use std::collections::HashMap;
use std::path::Path;

/// Loads i18n-protos Resources from provided file path.
pub fn load_locale_resource_file(locale: &Path) -> Result<Resources, Error> {
    let file_bytes = std::fs::read(locale)?;
    serialization::parse_resources(file_bytes.as_slice())
        .map_err(|err| Error::from(format!("Error parsing locale file {:?}: {:?}", locale, err)))
}

/// Converts an i18n-protos Resources representation of a locale to internal Harry App locale.
pub(crate) fn convert_to_harry_locale(resources: Resources) -> Result<LocalizedResources, Error> {
    let mut harry_app_locale = LocalizedResources { resources: HashMap::new() };
    let Resources { strings, string_arrays, plurals, .. } = resources;
    for element in strings {
        harry_app_locale
            .resources
            .insert(element.resource_name.clone(), LocalizedElement::String(element));
    }
    for element in string_arrays {
        harry_app_locale
            .resources
            .insert(element.resource_name.clone(), LocalizedElement::StringArray(element));
    }
    for element in plurals {
        harry_app_locale
            .resources
            .insert(element.resource_name.clone(), LocalizedElement::Plural(element));
    }
    Ok(harry_app_locale)
}
