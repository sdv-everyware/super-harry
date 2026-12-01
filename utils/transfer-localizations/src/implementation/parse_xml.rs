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

use log::error;
// TODO: migrate to another xml parser
use protobuf::Enum;
use quick_xml::events::Event;
use quick_xml::Reader;
use std::{collections::HashMap, io::BufRead};

use crate::implementation::error::Error;
use i18n_protos::locale_resources::{
    PluralElement, PluralItem, Quantity, Resources, StringArrayElement, StringElement, StringItem,
};

const NAME_ATTR: &str = "name";
const ITEM_TAG: &str = "item";
const PLURALS_TAG: &str = "plurals";
const QUANTITY_TAG: &str = "quantity";
const STRING_ARRAY_TAG: &str = "string-array";
const STRING_TAG: &str = "string";
const TEXT_TAG: &str = "text";

pub fn parse_xml<R: BufRead>(reader: &mut Reader<R>) -> Result<Resources, Error> {
    let mut buf = Vec::new();
    let mut resources = Resources::default();
    let mut current_element: Option<HashMap<String, String>> = None;
    let mut current_tag: Option<String> = None;
    let mut plural_parent: bool = false;
    let mut string_item_array = Vec::new();
    let mut plurals_item_array = Vec::new();

    loop {
        match reader.read_event_into(&mut buf) {
            Ok(Event::Start(ref e)) => {
                let tag_name = e.name().0.to_vec();
                let tag_name_str = String::from_utf8(tag_name).unwrap();
                current_tag = Some(tag_name_str.clone());

                if tag_name_str == STRING_TAG
                    || tag_name_str == STRING_ARRAY_TAG
                    || tag_name_str == PLURALS_TAG
                {
                    current_element = Some(HashMap::new());

                    if tag_name_str == STRING_TAG {
                        current_element
                            .as_mut()
                            .unwrap()
                            .insert(TEXT_TAG.to_owned(), "".to_owned());
                    }

                    plural_parent = tag_name_str == PLURALS_TAG;

                    // Copy element attributes
                    for attr in e.attributes() {
                        let attr = attr.unwrap();
                        let key = String::from_utf8(attr.key.0.to_vec()).unwrap();
                        let value = attr.unescape_value().unwrap().into_owned();
                        current_element.as_mut().unwrap().insert(key, value);
                    }
                } else if plural_parent {
                    let mut quantity_element: Option<HashMap<String, String>> =
                        Some(HashMap::new());
                    // Copy element attributes
                    for attr in e.attributes() {
                        let attr = attr.unwrap();
                        let key = String::from_utf8(attr.key.0.to_vec()).unwrap();
                        let value = attr.unescape_value().unwrap().into_owned();
                        quantity_element.as_mut().unwrap().insert(key, value);
                    }

                    plurals_item_array.push(PluralItem {
                        quantity: Quantity::from_str(
                            quantity_element.unwrap().get(QUANTITY_TAG).unwrap(),
                        )
                        .ok_or(Error::new("Got unexpected value for quantity"))?
                        .into(),
                        text: String::new(),
                        special_fields: Default::default(),
                    });
                } else if let Some(element) = &mut current_element {
                    element.insert(tag_name_str, String::new()); // For 'item' tags within 'string-array'
                }

                buf.clear();
            }
            Ok(Event::Text(e)) => {
                if let (Some(element), Some(tag)) = (&mut current_element, &current_tag) {
                    //println!("Element: {:#?}  Tag: {} ", element, tag);

                    let text_raw = reader.decoder().decode(&e).unwrap();
                    let text = quick_xml::escape::unescape(&text_raw).unwrap().into_owned();

                    if tag == ITEM_TAG {
                        if plural_parent {
                            let mut plural_item = plurals_item_array.pop().unwrap();
                            plural_item.text = text;

                            plurals_item_array.push(plural_item);
                        } else {
                            string_item_array.push(StringItem {
                                text: text.clone(),
                                special_fields: Default::default(),
                            });
                        }
                    } else if let Some(value) = element.get_mut(tag) {
                        *value += &text;
                    } else if let Some(value) = element.get_mut(TEXT_TAG) {
                        *value += &text;
                    }
                }

                buf.clear();
            }
            Ok(Event::End(ref e)) => {
                let tag_name = e.name().0.to_vec();
                let tag_name_str = String::from_utf8(tag_name).unwrap();

                if tag_name_str == STRING_TAG {
                    if let Some(element) = current_element.take() {
                        let string_element = StringElement {
                            resource_name: element
                                .get(NAME_ATTR)
                                .unwrap_or(&String::new())
                                .to_string(),
                            text: element.get(TEXT_TAG).unwrap_or(&String::new()).to_string(),
                            special_fields: Default::default(),
                        };
                        resources.strings.push(string_element);
                    }
                } else if tag_name_str == STRING_ARRAY_TAG {
                    if let Some(element) = current_element.take() {
                        let mut string_array_element = StringArrayElement {
                            resource_name: element
                                .get(NAME_ATTR)
                                .unwrap_or(&String::new())
                                .to_string(),
                            items: Vec::new(),
                            special_fields: Default::default(),
                        };

                        // Collect 'item' values
                        if !string_item_array.is_empty() {
                            string_array_element.items = std::mem::take(&mut string_item_array);
                        }

                        resources.string_arrays.push(string_array_element);
                    }
                } else if tag_name_str == PLURALS_TAG {
                    if let Some(element) = current_element.take() {
                        let mut plurals_array_element = PluralElement {
                            resource_name: element
                                .get(NAME_ATTR)
                                .unwrap_or(&String::new())
                                .to_string(),
                            items: Vec::new(),
                            special_fields: Default::default(),
                        };

                        // Collect 'item' values
                        if !plurals_item_array.is_empty() {
                            plurals_array_element.items = std::mem::take(&mut plurals_item_array);
                        }

                        resources.plurals.push(plurals_array_element);
                    }
                }
                current_tag = None;
                buf.clear();
            }
            Ok(Event::Eof) => break,
            Err(e) => error!("Error at position {}: {:?}", reader.buffer_position(), e),
            _ => (),
        }
    }

    Ok(resources)
}

#[cfg(test)]
mod tests {

    use super::*;
    use i18n_protos::serialization::parse_resources;
    use i18n_protos::serialization::serialize_resources;

    #[test]
    fn test_xml_to_protobuf() {
        let xml_string = br#"
            <?xml version="1.0" encoding="utf-8"?>
            <resources>
                <string name="label_loading"
                description="[CHAR_LIMIT=20]"
                translatable="true">Loading...\u0020</string>
                <string name="label_"
                description="[CHAR_LIMIT=5]"
                translatable="true">...
                </string>
                <plurals name="numberOfSongsAvailable">
                    <item quantity="one">%d song found.</item>
                    <item quantity="other">%d songs found.</item>
                </plurals>
                <string-array name="label_1_mi_sutter_st"
                description="[CHAR_LIMIT=25]"
                translatable="true">
                <item>1\u0020</item>
                <item>mi Sutter st</item>
            </string-array>
            </resources>
        "#;

        let xml_string = String::from_utf8_lossy(xml_string).to_string();
        let mut reader = Reader::from_str(xml_string.as_str());

        match parse_xml(&mut reader) {
            Ok(resources) => {
                let protobuf_bytes =
                    serialize_resources(&resources).expect("Could not serialize resource");

                // Deserialize the Protobuf bytes
                let new_resources =
                    parse_resources(protobuf_bytes.as_slice()).expect("Could not parse resource");

                assert_eq!(resources, new_resources);
            }

            Err(e) => {
                error!("Error during cargo test: {} ", e);
                assert!(false);
            }
        }
    }
}
