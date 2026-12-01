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

use dc_bundle::design_compose_definition::{
    DesignComposeDefinition, DesignComposeDefinitionHeader,
};
use har_platform_api::commlib::api::GenericResponse;
use har_platform_api::commlib::responder::ResponseHandler;
use har_platform_api::error::Error;
use har_platform_api::looper::LooperMessage;
use harry::document::save_serialized_design_doc;
use harry::document::{check_path_traversal, load_serialized_design_doc};
use harry::reducer::Actions;
use harry::state::FigmaDocumentLoader;
use log::{info, warn};
use std::sync::mpsc::Sender;
use std::time::Instant;

/// Loads a figma document from the local disk.
/// Loads documents from the [base_path] directory.
pub struct LocalDiskFigmaLoader {
    base_path: String,
}

impl LocalDiskFigmaLoader {
    /// Creates a new instance of the local disk figma loader.
    pub fn new(base_path: String) -> Self {
        LocalDiskFigmaLoader { base_path }
    }
}

impl FigmaDocumentLoader for LocalDiskFigmaLoader {
    fn load_document(
        &self,
        figma_doc_id: &str,
    ) -> Result<(DesignComposeDefinitionHeader, DesignComposeDefinition), Error> {
        check_path_traversal(figma_doc_id)?;
        let mut figma_document_path = format!("{}/{}", self.base_path, figma_doc_id);
        if !std::path::Path::new(&figma_document_path).exists() && !figma_doc_id.ends_with(".dcf") {
            let path_with_ext = format!("{}.dcf", figma_document_path);
            if std::path::Path::new(&path_with_ext).exists() {
                figma_document_path = path_with_ext;
            }
        }
        let startup = Instant::now();
        println!("Deserializing document at: {}", &figma_document_path);

        let (header, doc) = load_serialized_design_doc(&figma_document_path)?;

        info!("Fetched document");
        info!("  DC Version: {}", header.dc_version);
        info!("  Doc ID: {}", header.id);
        info!("  Version: {}", header.response_version);
        info!("  Name: {}", header.name);
        info!("  Last Modified: {}", &header.last_modified);

        info!(
            "{:?} / deserialized ok!: {}; top-level nodes: {}",
            Instant::now().duration_since(startup),
            &header.name,
            &doc.views.len()
        );
        Ok((header, doc))
    }

    fn save_document(
        &self,
        id: &str,
        header: &DesignComposeDefinitionHeader,
        doc: &DesignComposeDefinition,
    ) -> Result<(), Error> {
        check_path_traversal(id)?;
        let mut figma_document_path = format!("{}/{}", self.base_path, id);
        if !id.ends_with(".dcf") {
            figma_document_path = format!("{}.dcf", figma_document_path);
        }
        save_serialized_design_doc(&figma_document_path, header, doc)?;
        Ok(())
    }
}

/// Shuts down the looper and reducer in case of an error.
pub struct ShutdownOnGenericErrorResponseHandler<CustomActionsType> {
    actions_tx: Sender<Actions<CustomActionsType>>,
    looper_tx: Sender<LooperMessage>,
}

impl<CustomActionsType> ShutdownOnGenericErrorResponseHandler<CustomActionsType> {
    /// Creates a new instance of this handler.
    pub fn new(
        actions_tx: Sender<Actions<CustomActionsType>>,
        looper_tx: Sender<LooperMessage>,
    ) -> Self {
        Self { actions_tx, looper_tx }
    }
}

impl<CustomActionsType> ResponseHandler<GenericResponse>
    for ShutdownOnGenericErrorResponseHandler<CustomActionsType>
{
    fn handle_response(&self, response: Result<GenericResponse, ()>) {
        match response.unwrap_or(GenericResponse::ErrorProcessingRequest) {
            GenericResponse::Ok => info!("Document loaded successfully"),
            GenericResponse::ErrorProcessingRequest => {
                info!("Failed to load document, exiting.");
                if self.actions_tx.send(Actions::Exit).is_err() {
                    warn!("Cannot send shutdown request to reducer.");
                }
                if self.looper_tx.send(LooperMessage::Exit).is_err() {
                    warn!("Cannot send shutdown request to looper.");
                }
                warn!("Shutdown requests were sent.");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry::state::FigmaDocumentLoader;

    const DOCID: &str = "test-document";

    // To renew the data/test-document, use
    // cargo run --bin fetch-figma-doc -- --doc-id="cluster_legacy.dcf" --api-key=${FIGMA_ACCESS_TOKEN} --nodes="#Stage" --output crates/reference/harry-app-utils/data/test-document
    #[test]
    fn test_load_document() {
        #[cfg(not(soong))]
        let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), "data");
        #[cfg(soong)]
        let path = "data".to_string();
        let loader = LocalDiskFigmaLoader::new(path);
        let (header, _doc) = loader.load_document(DOCID).expect("Cannot load document");

        // This file still has an original doc id set to SB6ME0eT2ku8rFT7Y3eBX8
        assert_eq!(header.id, "SB6ME0eT2ku8rFT7Y3eBX8");
    }

    #[test]
    fn test_load_document_fails() {
        #[cfg(not(soong))]
        let path = format!("{}/{}", env!("CARGO_MANIFEST_DIR"), "data");
        #[cfg(soong)]
        let path = "data".to_string();
        let loader = LocalDiskFigmaLoader::new(path);
        let doc = loader.load_document("foobar-does-not-exist");
        assert!(doc.is_err());
    }
}
