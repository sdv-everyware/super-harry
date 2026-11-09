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

use har_platform_api::error::Error;

use dc_bundle::Error as DcError;

use dc_bundle::design_compose_definition::{
    DesignComposeDefinition, DesignComposeDefinitionHeader,
};
use log::debug;
use protobuf::{CodedInputStream, Message};
use std::fs::File;
use std::io::Read;
use std::io::Write;
use std::path::{Component, Path};

/// A helper method to load a serialized design doc from figma.
#[tracing::instrument(skip_all)]
pub fn load_serialized_design_doc<P>(
    figma_document_path: P,
) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error>
where
    P: AsRef<Path> + std::fmt::Debug,
{
    debug!("Deserializing Figma document at: {:?}", &figma_document_path);
    let mut document_file = File::open(&figma_document_path).map_err(|err| {
        Error::Msg(format!(
            "Could not open Figma document at: {:?}. Error: {:?}",
            &figma_document_path, err
        ))
    })?;

    let mut buf: Vec<u8> = vec![];
    let bytes = document_file.read_to_end(&mut buf)?;
    debug!("Serialized Design doc: Read {} bytes", bytes);

    deserialize_header_and_document(&buf)
}

/// Deserialize the document header and body.
pub fn deserialize_header_and_document(
    buf: &[u8],
) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error> {
    decode_dcd_with_header(buf)
        .map_err(|err| Error::Msg(format!("Error parsing document: {:?}", err)))
}

/// A helper method do save serialized figma design docs.
#[tracing::instrument(skip_all)]
pub fn save_serialized_design_doc<P>(
    design_doc_path: P,
    header: &DesignComposeDefinitionHeader,
    doc: &DesignComposeDefinition,
) -> Result<(), Error>
where
    P: AsRef<Path>,
{
    let mut output = File::create(design_doc_path)?;

    let doc_bytes = serialize_header_and_document(header, doc)?;

    output
        .write_all(doc_bytes.as_slice())
        .map_err(|err| Error::Msg(format!("Error writing document: {:?}", err)))
}

/// Serialize the document header and body.
pub fn serialize_header_and_document(
    header: &DesignComposeDefinitionHeader,
    doc: &DesignComposeDefinition,
) -> Result<Vec<u8>, Error> {
    encode_dcd_with_header(header, doc)
        .map_err(|err| Error::Msg(format!("Error encoding document: {:?}", err)))
}

fn encode_dcd_with_header(
    header: &DesignComposeDefinitionHeader,
    doc: &DesignComposeDefinition,
) -> Result<Vec<u8>, DcError> {
    let mut encoded = header
        .write_length_delimited_to_bytes()
        .map_err(|e| DcError::ProtobufWriteError(format!("Failed to write header: {}", e)))?;
    encoded.append(
        &mut doc.write_length_delimited_to_bytes().map_err(|e| {
            DcError::ProtobufWriteError(format!("Failed to write definition: {}", e))
        })?,
    );
    Ok(encoded)
}

// TODO(b/405179978): Use encode/decode methods from DC v35 that has a fix for decoding.
fn decode_dcd_with_header(
    data: &[u8],
) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), DcError> {
    let mut cis = CodedInputStream::from_bytes(data);
    let header_len = cis.read_raw_varint32().map_err(|_| DcError::DecodeError())?;
    let header_limit = cis.push_limit(header_len as u64).map_err(|_| DcError::DecodeError())?;
    let header = DesignComposeDefinitionHeader::parse_from(&mut cis)
        .map_err(|e| DcError::DCDLoadError(format!("Failed to parse header: {}", e)))?;
    cis.pop_limit(header_limit);

    // Ensure the version of the document matches this version of automotive design compose.
    if header.dc_version != DesignComposeDefinitionHeader::current_version() {
        return Err(DcError::DCDLoadError(format!(
            "DesignComposeDefinition incorrect version. Expected {} Found: {}",
            DesignComposeDefinitionHeader::current_version(),
            header.dc_version
        )));
    }

    let dcd_length = cis.read_raw_varint32().map_err(|_| DcError::DecodeError())?;
    let dcd_limit = cis.push_limit(dcd_length as u64).map_err(|_| DcError::DecodeError())?;
    let dcd = DesignComposeDefinition::parse_from(&mut cis)
        .map_err(|e| DcError::DCDLoadError(format!("Failed to parse DCD: {}", e)))?;
    cis.pop_limit(dcd_limit);

    Ok((header, dcd))
}

/// Sanitize document id to prevent path traversal attacks.
// See: b/405432623
pub fn check_path_traversal(figma_doc_id: &str) -> Result<(), Error> {
    // Disallow leaving the base path by using `..`.
    if Path::new(figma_doc_id).components().any(|component| {
        component == Component::ParentDir
            || component == Component::CurDir
            || component == Component::RootDir
    }) {
        return Err(Error::Msg(format!("Invalid document id: {}", figma_doc_id)));
    }
    Ok(())
}

#[cfg(test)]
mod test {
    use super::*;

    #[test]
    fn test_load_serialized_design_doc() {
        #[cfg(not(soong))]
        let path = format!(
            "{}/{}",
            env!("CARGO_MANIFEST_DIR"),
            "../../service/harry-prebuilt/data/assets/common/figma/SB6ME0eT2ku8rFT7Y3eBX8"
        );
        #[cfg(soong)]
        let path = "common/figma/SB6ME0eT2ku8rFT7Y3eBX8";

        #[cfg(target_os = "android")]
        let temp_path = "/data/local/tmp/tmp_SB6ME0eT2ku8rFT7Y3eBX8_saved".to_owned();

        #[cfg(target_os = "linux")]
        let temp_path = {
            let dir = std::env::temp_dir();
            let path = dir.join("tmp_SB6ME0eT2ku8rFT7Y3eBX8_saved");
            let path = path.to_str().expect("No path");
            path.to_string()
        };

        // check if exists
        let path = Path::new(&path);
        if !path.exists() {
            panic!("Cannot find source document. Please check if the document exists.");
        }
        // Given: Load the main document + header from the disk.
        let (header, doc) = load_serialized_design_doc(path)
            .expect("Can't load existing document. Please check if needs to be updated.");
        // Then: Save the known good doc to a tmp path.
        save_serialized_design_doc(&temp_path, &header, &doc)
            .unwrap_or_else(|err| panic!("Error saving doc to {temp_path:?}: {err:?}"));
        // Then: try to load it.
        let (new_header, _new_doc) = load_serialized_design_doc(&temp_path)
            .expect("Can't load saved doc. Likely, there is a parsing error.");
        // Expect: headers properties are the same.
        assert_eq!(new_header.id, header.id);
        assert_eq!(new_header.name, header.name);
        assert_eq!(new_header.last_modified, header.last_modified);
        assert_eq!(new_header.dc_version, header.dc_version);
    }

    #[test]
    fn test_load_serialized_design_doc_file_not_found() {
        let result = load_serialized_design_doc("non_existent_file");
        assert!(result.is_err());
    }

    #[test]
    fn test_save_serialized_design_doc_invalid_path() {
        let header = DesignComposeDefinitionHeader::new();
        let doc = DesignComposeDefinition::new();
        let result = save_serialized_design_doc("/invalid_path/doc", &header, &doc);
        assert!(result.is_err());
    }

    #[test]
    fn test_deserialize_header_and_document_invalid_data() {
        let data = vec![1, 2, 3];
        let result = deserialize_header_and_document(&data);
        assert!(result.is_err());
    }

    #[test]
    fn test_check_path_traversal_valid() {
        assert!(check_path_traversal("valid_doc_id").is_ok());
        assert!(check_path_traversal("subdir/valid_doc_id").is_ok());
        assert!(check_path_traversal("doc-id-with-hyphens").is_ok());
        assert!(check_path_traversal("doc_id_with_underscores").is_ok());
    }
    #[test]
    fn test_check_path_traversal_invalid_parent_dir() {
        let result = check_path_traversal("../secret_file");
        assert!(result.is_err());
        assert_eq!(
            result.unwrap_err().to_string(),
            "Error: \"Invalid document id: ../secret_file\""
        );
    }

    #[test]
    fn test_check_path_traversal_invalid_current_dir() {
        let result = check_path_traversal(".");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Error: \"Invalid document id: .\"");
    }

    #[test]
    fn test_check_path_traversal_invalid_root_dir() {
        let result = check_path_traversal("/");
        assert!(result.is_err());
        assert_eq!(result.unwrap_err().to_string(), "Error: \"Invalid document id: /\"");
    }
}
