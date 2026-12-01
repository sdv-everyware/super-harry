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

use std::env;
use std::process::Command;
use std::thread;
use std::time::Duration;

use har_platform_api::error::Error;
use log::info;

use crate::tests::ParityTest;
use std::path::{Path, PathBuf};

const MAX_RETRIES: u32 = 5;
const INITIAL_BACKOFF_MS: u64 = 1000;

/// Traverse all tests and collate nodes needed over all test docs.
/// Then, if tests are not present in a given document, download
/// a new serialized version.
pub fn load_figma_doc(output_file: &Path, test: &ParityTest) -> Result<(), Error> {
    if test.doc_id.ends_with(".dcf") {
        let source_path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("../../service/harry-prebuilt/data/assets/common/figma")
            .join(test.doc_id);
        if source_path.exists() {
            std::fs::copy(&source_path, output_file)?;
            return Ok(());
        } else {
            return Err(Error::Msg(format!(
                "Local prebuilt DCF file not found: {:?}",
                source_path
            )));
        }
    }
    download_doc(test, output_file)
}

fn download_doc(test: &ParityTest, output_file: &Path) -> Result<(), Error> {
    info!(
        "Downloading figma document: {}, node {} to file {}",
        &test.doc_id,
        test.node,
        &output_file.display()
    );

    let figma_api_key =
        env::var("FIGMA_ACCESS_TOKEN").expect("No FIGMA_ACCESS_TOKEN env variable.");

    let mut retries = 0;
    loop {
        // Note: Technically the dc_figma_import fetch could be called directly,
        // but since the arg fields are not marked as "pub" we currently have to
        // wrap it with the fetch-figma-doc binary.
        let download_figma_output = Command::new("cargo")
            .arg("run")
            .arg("-p")
            .arg("figma-utils")
            .arg("--bin")
            .arg("fetch-figma-doc")
            .arg("--")
            .arg(format!("--api-key={}", figma_api_key))
            .arg(format!("--doc-id={}", test.doc_id))
            .arg(format!("--nodes={}", test.node))
            .arg(format!("--output={}", output_file.display()))
            .output()
            .expect("Failed to copy directory");

        if download_figma_output.status.success() {
            return Ok(());
        }

        let stderr = String::from_utf8_lossy(&download_figma_output.stderr);
        if stderr.contains("429") {
            if retries >= MAX_RETRIES {
                return Err(Error::Msg(format!(
                    "Too many requests to Figma API after {} retries.",
                    MAX_RETRIES
                )));
            }
            let backoff_ms = INITIAL_BACKOFF_MS * 2u64.pow(retries);
            thread::sleep(Duration::from_millis(backoff_ms));
            retries += 1;
        } else {
            return Err(Error::from(format!(
                "STDOUT:{:?}\nSTDERR:{:?}",
                String::from_utf8(download_figma_output.stdout),
                String::from_utf8(download_figma_output.stderr)
            )));
        }
    }
}
