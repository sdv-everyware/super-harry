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

/// Representation for different localizable resources in Harry
#[derive(Debug, PartialEq, Eq)]
pub enum LocalizedResource {
    /// A single piece of localized text.
    Text(LocalizedText),
    /// A list of localized text strings.
    TextList(LocalizedTextList),
}

/// Resource object for a localized text.
#[derive(Debug, PartialEq, Eq)]
pub struct LocalizedText {
    /// The actual localized text content.
    pub text: String,
}

impl LocalizedText {
    /// Creates a new `LocalizedText` instance.
    pub fn new<S>(text: S) -> Self
    where
        S: Into<String>,
    {
        LocalizedText { text: text.into() }
    }
}

/// Resource object for a localized list of texts.
#[derive(Debug, PartialEq, Eq)]
pub struct LocalizedTextList {
    /// A vector containing individual `LocalizedText` items.
    pub texts: Vec<LocalizedText>,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_localized_text_new() {
        let text_str = "Hello, world!";
        let localized_text = LocalizedText::new(text_str);
        assert_eq!(localized_text, LocalizedText { text: "Hello, world!".to_string() });

        let text_string = String::from("Hello, String!");
        let localized_text_from_string = LocalizedText::new(text_string.clone());
        assert_eq!(localized_text_from_string, LocalizedText { text: text_string });
    }

    #[test]
    fn test_localized_text_list() {
        let text1 = LocalizedText::new("Item 1");
        let text2 = LocalizedText::new("Item 2");
        let list = LocalizedTextList { texts: vec![text1, text2] };

        let resource = LocalizedResource::TextList(list);

        if let LocalizedResource::TextList(inner_list) = resource {
            assert_eq!(inner_list.texts.len(), 2);
            assert_eq!(inner_list.texts[0].text, "Item 1");
            assert_eq!(inner_list.texts[1].text, "Item 2");
        } else {
            panic!("Expected LocalizedResource::TextList");
        }
    }
}
