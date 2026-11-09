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

use crate::locale_files::to_file_name;
use crate::locale_files::to_locale;
use crate::locale_loading::convert_to_harry_locale;
use crate::locale_loading::load_locale_resource_file;
use har_platform_api::error::Error;
use har_platform_api::i18n::api::LocalizedContentProvider;
use har_platform_api::i18n::locale::Locale;
use har_platform_api::i18n::localized_resource::LocalizedResource;
use har_platform_api::i18n::localized_resource::LocalizedText;
use har_platform_api::i18n::localized_resource::LocalizedTextList;
use i18n_protos::locale_resources::PluralElement;
use i18n_protos::locale_resources::StringArrayElement;
use i18n_protos::locale_resources::StringElement;
use log::trace;
use std::collections::HashMap;
use std::fs;
use std::path::PathBuf;

/// Internal representation of a Locale, containing all the localized resources.
#[derive(Debug)]
pub(crate) struct LocalizedResources {
    /// Map of resource names to their localized elements.
    pub resources: HashMap<String, LocalizedElement>,
}

/// Represents a localized element, which can be a string, a string array, or pluralized text.
#[derive(Debug, PartialEq)]
pub enum LocalizedElement {
    /// Represents a single string.
    String(StringElement),
    /// Represents a string array.
    StringArray(StringArrayElement),
    /// Represents pluralized text.
    Plural(PluralElement),
}

/// Reference implementation of a provider for localized resources.
pub struct HarryLocalizedContentProvider {
    current_locale: Locale,
    locales: HashMap<Locale, LocalizedResources>,
}

impl Default for HarryLocalizedContentProvider {
    fn default() -> Self {
        let mut locales = HashMap::new();
        locales.insert(Locale::Default, LocalizedResources { resources: HashMap::new() });
        Self { current_locale: Locale::Default, locales }
    }
}

impl std::fmt::Debug for HarryLocalizedContentProvider {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("HarryLocalizedContentProvider")
            .field("available_locales", &self.locales.keys())
            .finish()
    }
}

impl HarryLocalizedContentProvider {
    /// Instantiates new localized content provider by loading listed locales.
    pub fn new(locale_directory: &PathBuf) -> Result<Self, Error> {
        if !locale_directory.is_dir() {
            return Err(Error::from(format!(
                "Failed to read directory for locales {:?}",
                locale_directory
            )));
        }

        let mut languages = HashMap::new();
        let locale_files = fs::read_dir(locale_directory)
            .map_err(|err| Error::from(format!("Error reading locales {:?}", err)))?;
        for locale_file_result in locale_files {
            let locale_file = locale_file_result?;
            if !locale_file.path().is_file() {
                return Err(Error::from(format!(
                    "Error reading locale from {:?}",
                    locale_file.path()
                )));
            }
            let resources = load_locale_resource_file(&locale_file.path())?;
            let language = convert_to_harry_locale(resources)?;

            let file_name = locale_file.file_name().into_string().map_err(|err| {
                Error::from(format!(
                    "Error reading file_name for {:?}: {:?}",
                    &locale_file.path(),
                    err
                ))
            })?;

            let locale = to_locale(file_name);
            languages.insert(locale, language);
        }
        if !languages.contains_key(&Locale::Default) {
            return Err(Error::from(format!(
                "Error creating localized content provider, expected one default locale file with name {:?}",
                to_file_name(&Locale::Default)
            )));
        }
        Ok(HarryLocalizedContentProvider { current_locale: Locale::Default, locales: languages })
    }

    /// Lists all locales available.
    pub fn available_locales(&self) -> Vec<&Locale> {
        self.locales.keys().collect()
    }
}

impl LocalizedContentProvider for HarryLocalizedContentProvider {
    fn set_locale(&mut self, locale: &Locale) {
        self.current_locale = locale.clone();
    }

    fn current_locale(&self) -> &Locale {
        &self.current_locale
    }

    /// Returns the localized element for provided resource name.
    fn localize(&self, locale: &Locale, resource_name: &String) -> Option<LocalizedResource> {
        if let Some(locale_resources) = self.locales.get(locale) {
            if let Some(element) = locale_resources.resources.get(resource_name) {
                match element {
                    LocalizedElement::String(string_element) => {
                        return Some(LocalizedResource::Text(LocalizedText::new(
                            &string_element.text,
                        )));
                    }
                    LocalizedElement::StringArray(string_array_element) => {
                        return Some(LocalizedResource::TextList(LocalizedTextList {
                            texts: string_array_element
                                .items
                                .iter()
                                .map(|item| LocalizedText::new(&item.text))
                                .collect(),
                        }));
                    }
                    // TODO(b/353766432): Resolve pluralized text here using data from the model.
                    LocalizedElement::Plural(_) => {
                        return Some(LocalizedResource::Text(LocalizedText::new(
                            "PLURALIZED TEXT PLACEHOLDER",
                        )));
                    }
                }
            }
        }

        // Implements fallback if the resource did not exist in the given locale.
        // This implementation is based on RFC 4647 Lookup
        // (https://datatracker.ietf.org/doc/html/rfc4647#section-3.4)
        // and similar to the Android locale lookup. Harry lookup is a bit simpler than Android as
        // Harry only supports a single selected locale, rather than a prioritized list as used in
        // Android. (https://developer.android.com/reference/java/util/Locale#lookup)
        match locale {
            Locale::DesignDefault => {
                log::error!(
                    "Unsupported operation: Tried to localize string to Locale::DesignDefault"
                );
                None
            }
            Locale::Default => {
                log::error!("Failed to find localized resource {:?} ", resource_name);
                None
            }
            Locale::LocaleString(locale_string) => {
                let Some(last_dash_index) = locale_string.rfind('-') else {
                    return self.localize(&Locale::Default, resource_name);
                };
                trace!(
                    "Resource {:?} missing in locale {:?}, trying fallback locale",
                    resource_name,
                    locale
                );
                self.localize(
                    &Locale::LocaleString(locale_string.split_at(last_dash_index).0.into()),
                    resource_name,
                )
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n_protos::locale_resources::Resources;
    use i18n_protos::locale_resources::StringItem;

    const LABEL_PROJECT_STATUS: &str = "label_project_status";
    const LABEL_THANK_YOU_RESPONSE: &str = "label_thank_you_response";
    const LABEL_COUNTER: &str = "label_counter";

    fn get_en_resources() -> LocalizedResources {
        convert_to_harry_locale(Resources {
            strings: vec![
                StringElement {
                    resource_name: LABEL_PROJECT_STATUS.into(),
                    text: "Huge Success".into(),
                    ..Default::default()
                },
                StringElement {
                    resource_name: LABEL_THANK_YOU_RESPONSE.into(),
                    text: "You're Welcome".into(),
                    ..Default::default()
                },
            ],
            string_arrays: vec![StringArrayElement {
                resource_name: LABEL_COUNTER.into(),
                items: vec![
                    StringItem { text: "One".into(), ..Default::default() },
                    StringItem { text: "Two".into(), ..Default::default() },
                    StringItem { text: "Three".into(), ..Default::default() },
                ],
                ..Default::default()
            }],
            plurals: vec![],
            ..Default::default()
        })
        .expect("Error converting locale resources to Harry format")
    }
    fn get_fr_resources() -> LocalizedResources {
        convert_to_harry_locale(Resources {
            strings: vec![StringElement {
                resource_name: LABEL_THANK_YOU_RESPONSE.into(),
                text: "De rien".into(),
                ..Default::default()
            }],
            string_arrays: vec![StringArrayElement {
                resource_name: LABEL_COUNTER.into(),
                items: vec![
                    StringItem { text: "Une".into(), ..Default::default() },
                    StringItem { text: "Deux".into(), ..Default::default() },
                    StringItem { text: "Trois".into(), ..Default::default() },
                ],
                ..Default::default()
            }],
            plurals: vec![],
            ..Default::default()
        })
        .expect("Error converting locale resources to Harry format")
    }

    fn get_fr_ca_resources() -> LocalizedResources {
        convert_to_harry_locale(Resources {
            strings: vec![StringElement {
                resource_name: LABEL_THANK_YOU_RESPONSE.into(),
                text: "Bienvenue".into(),
                ..Default::default()
            }],
            string_arrays: vec![],
            plurals: vec![],
            ..Default::default()
        })
        .expect("Error converting locale resources to Harry format")
    }

    #[test]
    fn available_locales_returns_available_locales() {
        let locale_english: Locale = Locale::Default;
        let locale_french: Locale = Locale::LocaleString(String::from("fr"));
        let locale_canadian_french: Locale = Locale::LocaleString(String::from("fr-rCA"));

        let localized_content_provider = HarryLocalizedContentProvider {
            current_locale: Locale::Default,
            locales: HashMap::from_iter([
                (locale_english.clone(), get_en_resources()),
                (locale_french.clone(), get_fr_resources()),
                (locale_canadian_french.clone(), get_fr_ca_resources()),
            ]),
        };

        let mut available_locales = localized_content_provider.available_locales().clone();
        available_locales.sort();
        let mut expected_locales = [&locale_english, &locale_french, &locale_canadian_french];
        expected_locales.sort();
        assert_eq!(available_locales, expected_locales);
    }

    #[test]
    fn localize_returns_localized_element() {
        let locale_english: Locale = Locale::Default;
        let locale_french: Locale = Locale::LocaleString(String::from("fr"));
        let locale_canadian_french: Locale = Locale::LocaleString(String::from("fr-rCA"));

        let localized_content_provider = HarryLocalizedContentProvider {
            current_locale: Locale::Default,
            locales: HashMap::from_iter([
                (locale_english.clone(), get_en_resources()),
                (locale_french.clone(), get_fr_resources()),
                (locale_canadian_french.clone(), get_fr_ca_resources()),
            ]),
        };

        assert_eq!(
            localized_content_provider
                .localize(&locale_english, &LABEL_THANK_YOU_RESPONSE.to_string())
                .expect("Error getting localized resource"),
            LocalizedResource::Text(LocalizedText { text: "You're Welcome".into() })
        );
        assert_eq!(
            localized_content_provider
                .localize(&locale_french, &LABEL_THANK_YOU_RESPONSE.to_string())
                .expect("Error getting localized resource"),
            LocalizedResource::Text(LocalizedText { text: "De rien".into() })
        );
        assert_eq!(
            localized_content_provider
                .localize(&locale_canadian_french, &LABEL_THANK_YOU_RESPONSE.to_string())
                .expect("Error getting localized resource"),
            LocalizedResource::Text(LocalizedText { text: "Bienvenue".into() })
        );
    }

    #[test]
    fn localize_for_missing_asset_falls_back_to_matching_language() {
        let locale_english: Locale = Locale::Default;
        let locale_french: Locale = Locale::LocaleString(String::from("fr"));
        let locale_canadian_french: Locale = Locale::LocaleString(String::from("fr-rCA"));

        let localized_content_provider = HarryLocalizedContentProvider {
            current_locale: Locale::Default,
            locales: HashMap::from_iter([
                (locale_english.clone(), get_en_resources()),
                (locale_french.clone(), get_fr_resources()),
                (locale_canadian_french.clone(), get_fr_ca_resources()),
            ]),
        };

        // Falls back to french since there's no counter in Canadian french
        assert_eq!(
            localized_content_provider
                .localize(&locale_canadian_french, &LABEL_COUNTER.to_string())
                .expect("Error getting localized resource"),
            LocalizedResource::TextList(LocalizedTextList {
                texts: vec![
                    LocalizedText { text: "Une".into() },
                    LocalizedText { text: "Deux".into() },
                    LocalizedText { text: "Trois".into() },
                ],
            })
        );
    }

    #[test]
    fn localize_for_missing_asset_falls_back_to_default() {
        let locale_english: Locale = Locale::Default;
        let locale_french: Locale = Locale::LocaleString(String::from("fr"));
        let locale_canadian_french: Locale = Locale::LocaleString(String::from("fr-rCA"));

        let localized_content_provider = HarryLocalizedContentProvider {
            current_locale: Locale::Default,
            locales: HashMap::from_iter([
                (locale_english.clone(), get_en_resources()),
                (locale_french.clone(), get_fr_resources()),
                (locale_canadian_french.clone(), get_fr_ca_resources()),
            ]),
        };

        // Falls back to default since it's not defined in other languages
        assert_eq!(
            localized_content_provider
                .localize(&locale_canadian_french, &LABEL_PROJECT_STATUS.to_string())
                .expect("Error getting localized resource"),
            LocalizedResource::Text(LocalizedText { text: "Huge Success".into() })
        );
    }
}
