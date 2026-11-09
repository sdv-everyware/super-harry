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

use log::info;
// TODO: migrate to another xml parser
use crate::implementation::error::Error;
use crate::implementation::parse_xml::parse_xml;
use i18n_protos::serialization::serialize_resources;
use quick_xml::Reader;
use std::fs::{self, File};
use std::io::BufReader;
use std::path::Path;

/// Parses localized content XML from input_file, and serializes it as HAR protobuf in output_file.
pub fn transfer_localizations(input_file: &Path, output_file: &Path) -> Result<(), Error> {
    match File::open(input_file) {
        Ok(file) => {
            let reader = BufReader::new(file);

            let mut buf_reader = Reader::from_reader(Box::new(reader));

            match parse_xml(&mut buf_reader) {
                Ok(resources) => {
                    let ser_bytes = serialize_resources(&resources)
                        .map_err(|e| Error::new(format!("Failed to serialize resources: {}", e)))?;
                    fs::write(output_file, ser_bytes)
                        .map_err(|e| {
                            format!("Failed to write protobuf file '{:?}': {}", output_file, e)
                        })
                        .expect("Failed to write protobuf output file");

                    info!("Conversion complete! Protobuf file written to: {:?}", output_file);
                }

                Err(e) => {
                    return Err(Error::new(format!(
                        "Error: Could not convert to protobuf format {}",
                        e
                    )));
                }
            }
        }
        Err(e) => return Err(Error::new(format!("Failed to read input file: {}", e))),
    }
    Ok(())
}
