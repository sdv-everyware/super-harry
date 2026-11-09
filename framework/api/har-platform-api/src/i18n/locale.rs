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

/// Represents the locale to use when resolving localized assets.
#[derive(Debug, Hash, Eq, PartialEq, Clone, Ord, PartialOrd)]
pub enum Locale {
    /// Uses the default values from the Design Compose Definition, ignoring any localized assets.
    DesignDefault,

    /// Uses the default locale, similar to Androids default resource definition
    /// "res/values/strings.xml".
    Default,

    /// Locale identified by a string, commonly RFC-5646 style tags like "en", "en-US" or "fr".
    /// https://datatracker.ietf.org/doc/html/rfc5646#section-2
    LocaleString(String),
}
