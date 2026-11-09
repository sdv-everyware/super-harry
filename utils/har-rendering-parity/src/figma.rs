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

use crate::runner::RenderingParityRunnerArgs;
use crate::tests::ParityTest;
use figma_import::ProxyConfig;
use har_platform_api::error::Error;
use image::DynamicImage;
use serde::Deserialize;
use std::collections::HashMap;
use std::env;
use std::io::Cursor;
use std::io::Write;
use std::path::PathBuf;
use std::thread;
use std::time::Duration;
use ureq::Response;

const FIGMA_TOKEN_HEADER: &str = "X-Figma-Token";
const BASE_FILE_URL: &str = "https://api.figma.com/v1/files/";
const BASE_SCREENSHOT_URL: &str = "https://api.figma.com/v1/images/";
const MAX_RETRIES: u32 = 5;
const INITIAL_BACKOFF_MS: u64 = 1000;

fn http_fetch_with_retry(agent: &ureq::Agent, url: &str, api_key: &str) -> Result<Response, Error> {
    let mut retries = 0;
    loop {
        let response = agent.get(url).set(FIGMA_TOKEN_HEADER, api_key).call();

        match response {
            Ok(response) => return Ok(response),
            Err(ureq::Error::Status(429, _)) => {
                if retries >= MAX_RETRIES {
                    return Err(Error::Msg(format!(
                        "Too many requests to Figma API after {} retries.",
                        MAX_RETRIES
                    )));
                }
                let backoff_ms = INITIAL_BACKOFF_MS * 2u64.pow(retries);
                thread::sleep(Duration::from_millis(backoff_ms));
                retries += 1;
            }
            Err(e) => return Err(Error::Msg(e.to_string())),
        }
    }
}

fn http_fetch(api_key: &str, url: String, proxy_config: &ProxyConfig) -> Result<String, Error> {
    let mut agent_builder = ureq::AgentBuilder::new();
    let mut buffer = Vec::new();
    // Only HttpProxyConfig is supported.
    if let ProxyConfig::HttpProxyConfig(spec) = proxy_config {
        agent_builder = agent_builder.proxy(ureq::Proxy::new(spec).expect("Fail."));
    }

    let agent = agent_builder.build();
    http_fetch_with_retry(&agent, &url, api_key)?.into_reader().read_to_end(&mut buffer)?;

    let body = String::from_utf8(buffer)?;

    Ok(body)
}
// Get a hashmap from node NAMES to figma internal node IDs.
fn get_node_ids(doc_id: &str) -> Result<HashMap<String, String>, Error> {
    let figma_api_key =
        env::var("FIGMA_ACCESS_TOKEN").expect("No FIGMA_ACCESS_TOKEN env variable.");

    // Fetch the document...
    let document_url =
        format!("{}{}?plugin_data=shared&geometry=paths&branch_data=true", BASE_FILE_URL, doc_id,);
    let json: serde_json::Value = serde_json::from_str(
        http_fetch(&figma_api_key, document_url, &ProxyConfig::None)?.as_str(),
    )?;

    let mut node_names_to_ids_lookup = HashMap::new();

    fn visit_json(
        current_node: &serde_json::Value,
        node_names_to_ids_lookup: &mut HashMap<String, String>,
    ) {
        match current_node {
            serde_json::Value::Array(v) => {
                for iv in v.iter() {
                    visit_json(iv, node_names_to_ids_lookup);
                }
            }
            serde_json::Value::Object(v) => {
                if let Some(serde_json::Value::String(name)) = v.get("name") {
                    if let Some(serde_json::Value::String(id)) = v.get("id") {
                        node_names_to_ids_lookup.insert(name.clone(), id.clone());
                    }
                }
                for child in v.values() {
                    visit_json(child, node_names_to_ids_lookup);
                }
            }
            _ => {}
        }
    }

    visit_json(&json, &mut node_names_to_ids_lookup);

    Ok(node_names_to_ids_lookup)
}

fn get_image_url(doc_id: &str, node_id: &str) -> Result<String, Error> {
    let figma_api_key =
        env::var("FIGMA_ACCESS_TOKEN").expect("No FIGMA_ACCESS_TOKEN env variable.");

    // Fetch the document...
    let document_url = format!("{}{}?ids={}", BASE_SCREENSHOT_URL, doc_id, node_id);
    let json: serde_json::Value = serde_json::from_str(
        http_fetch(&figma_api_key, document_url, &ProxyConfig::None)?.as_str(),
    )?;

    // This struct is used to (partially) parse the HTTP response.
    // Please see Figma REST v1.0 API documentation for the full JSON format.
    #[derive(Deserialize)]
    struct ImageResponse {
        pub images: HashMap<String, String>,
    }
    let response: ImageResponse = serde_json::from_str(&json.to_string())?;

    if let Some(url) = response.images.get(node_id) {
        Ok(url.clone())
    } else {
        Err(Error::Msg("Failed to convert serde url to string.".into()))
    }
}

pub fn download_image(
    args: &RenderingParityRunnerArgs,
    test: &ParityTest,
) -> Result<PathBuf, Error> {
    let image_file_path = args.figma_screenshots_out.join(test.image_filename());

    // Downloading images is tough.
    // 1. we need the node "id" which is not the node "name".
    // Usually in figma we're dealing with (possibly ambiguous) node names, but node IDs are unique.
    // Node ids are usually in the form: `"id": "1:13",`
    let node_id_lookup = get_node_ids(test.doc_id)?;

    // 2. We use the node ids to query an export.
    let Some(node_id) = node_id_lookup.get(test.node) else {
        return Err(Error::Msg(format!(
            "Node id for node named {} not found in relevant figma document.",
            test.node
        )));
    };
    let image_url = get_image_url(test.doc_id, node_id)?;
    let (_, bytes) = http_fetch_image(image_url)?;

    let mut image_file = std::fs::File::create(&image_file_path)?;
    image_file.write_all(bytes.as_slice())?;

    Ok(image_file_path)
}

fn http_fetch_image(url: impl ToString) -> Result<(DynamicImage, Vec<u8>), Error> {
    let url = url.to_string();
    let agent = ureq::AgentBuilder::new().build();
    let figma_api_key =
        env::var("FIGMA_ACCESS_TOKEN").expect("No FIGMA_ACCESS_TOKEN env variable.");

    let body = http_fetch_with_retry(&agent, &url, &figma_api_key)?;

    let mut response_bytes: Vec<u8> = Vec::new();
    body.into_reader().read_to_end(&mut response_bytes)?;

    let img = match image::ImageReader::new(Cursor::new(response_bytes.as_slice()))
        .with_guessed_format()?
        .decode()
    {
        Ok(response) => response,
        Err(e) => {
            return Err(Error::Msg(format!(
                "Failed to create image from http response via error: {}",
                e
            )));
        }
    };

    Ok((img, response_bytes))
}
