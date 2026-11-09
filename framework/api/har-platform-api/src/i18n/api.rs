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

use crate::i18n::locale::Locale;
use crate::i18n::localized_resource::LocalizedResource;

/// Provider for localized content.
pub trait LocalizedContentProvider {
    /// Updates the current locale used by the provider.
    fn set_locale(&mut self, locale: &Locale);

    /// Returns the current locale used by the provider.
    fn current_locale(&self) -> &Locale;

    /// Retrieves localized content for the provided Locale.
    // In reference usage, this needs to have a known size at runtime
    #[allow(clippy::ptr_arg)]
    fn localize(&self, _locale: &Locale, _resource_name: &String) -> Option<LocalizedResource>;
}
