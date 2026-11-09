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

use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::i18n::localized_resource::LocalizedResource;

/// LocalizedContentProvider which never returns any localizations.
#[derive(Debug)]
pub struct NoLocalizationProvider {}

impl LocalizedContentProvider for NoLocalizationProvider {
    fn set_locale(&mut self, _locale: &Locale) {}

    fn current_locale(&self) -> &Locale {
        &Locale::Default
    }

    fn localize(&self, _locale: &Locale, _string: &String) -> Option<LocalizedResource> {
        None
    }
}
