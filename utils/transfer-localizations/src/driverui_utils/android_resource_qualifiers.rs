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
use regex::Error;
use regex::Regex;

/// Language config qualifiers are defined defined by a two-letter ISO 639-1 language code,
/// optionally followed by a two-letter ISO 3166-1-alpha-2 region code (preceded by lowercase r).
///
/// So for example:
/// French (fr): fr
/// French with Canadian regionalization (fr_CA): fr-rCA
/// https://developer.android.com/guide/topics/resources/providing-resources.html#QualifierRules
pub struct ResourceQualifierParser {
    lang_script_region: Regex,
    lang_script: Regex,
    lang_region: Regex,
    lang: Regex,
}
impl ResourceQualifierParser {
    pub fn new() -> Result<Self, Error> {
        Ok(ResourceQualifierParser {
            lang_script_region: Regex::new(
                r"^(?P<lang>[a-z]{2})-(?P<script>[A-Z][a-z]+)-r(?P<region>[A-Z]{2})",
            )?,
            lang_script: Regex::new(r"^(?P<lang>[a-z]{2})-(?P<script>[A-Z][a-z]+)")?,
            lang_region: Regex::new(r"^(?P<lang>[a-z]{2})-r(?P<region>[A-Z]{2})")?,
            lang: Regex::new(r"^(?P<lang>[a-z]{2})")?,
        })
    }

    pub fn resource_qualifier_to_locale(&self, qualifier: &String) -> Locale {
        if qualifier.starts_with("mcc") {
            panic!("Harry does not currently parse resources with mobile country code prefixes")
        }
        if let Some(capture) = self.lang_script_region.captures(qualifier) {
            return Locale::LocaleString(format!(
                "{}-{}-{}",
                &capture["lang"], &capture["script"], &capture["region"]
            ));
        }
        if let Some(capture) = self.lang_script.captures(qualifier) {
            return Locale::LocaleString(format!("{}-{}", &capture["lang"], &capture["script"]));
        }
        if let Some(capture) = self.lang_region.captures(qualifier) {
            return Locale::LocaleString(format!("{}-{}", &capture["lang"], &capture["region"]));
        }
        if let Some(capture) = self.lang.captures(qualifier) {
            return Locale::LocaleString(capture["lang"].to_string());
        }
        panic!("Unable to parse language from {:?}", qualifier);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_resource_qualifiers() -> Result<(), Error> {
        let parser = ResourceQualifierParser::new()?;

        assert_eq!(
            parser.resource_qualifier_to_locale(&String::from(
                "zh-Hant-rTW-resrouce-bunch-of-qualifiers-hdpi"
            )),
            Locale::LocaleString(String::from("zh-Hant-TW"))
        );
        assert_eq!(
            parser.resource_qualifier_to_locale(&String::from("zh-Hant-rTW")),
            Locale::LocaleString(String::from("zh-Hant-TW"))
        );
        assert_eq!(
            parser.resource_qualifier_to_locale(&String::from("fr-rCA")),
            Locale::LocaleString(String::from("fr-CA"))
        );
        assert_eq!(
            parser.resource_qualifier_to_locale(&String::from("zh-Hant")),
            Locale::LocaleString(String::from("zh-Hant"))
        );
        assert_eq!(
            parser.resource_qualifier_to_locale(&String::from("en")),
            Locale::LocaleString(String::from("en"))
        );
        Ok(())
    }
}
