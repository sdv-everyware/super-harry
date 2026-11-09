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

use log::{error, info, warn};
use std::{
    fs::{self, File},
    io::Read,
    path::Path,
};

use serde::{Deserialize, Serialize};
use serde_json::{self};

/// Structs and functions for building an assets folder
#[derive(Serialize, Deserialize, Debug)]
pub struct AssetNode {
    /// Name of the node.
    name: String,
    /// Child nodes of the current node.
    nodes: Option<Vec<AssetNode>>,
    /// List of files contained in the node.
    files: Option<Vec<String>>,
}

/// Process an assets folder.
/// Asset folder contains a list of JSON config files with structure
/// Described by the AssetNode struct.
pub fn process_assets(asset_dir: String, parent_folder_name: String) {
    let asset_path = Path::new(&asset_dir);
    if !asset_path.is_dir() {
        error!(" Error! Asset path is invalid.");
        return;
    }

    for entry in fs::read_dir(asset_dir).unwrap() {
        let entry = entry.expect("Failed to find directory entry");
        let path = entry.path();

        if path.is_file() && path.extension().unwrap() == "json" {
            let contents = match File::open(path.clone()) {
                Ok(mut file) => {
                    let mut contents = String::new();
                    file.read_to_string(&mut contents).expect("Failed to read JSON input file");
                    contents
                }
                Err(_) => {
                    error!("Failed to open JSON file");
                    String::new()
                }
            };

            if !contents.is_empty() {
                match serde_json::from_str(&contents) {
                    Ok(assets) => {
                        let parent_path = Path::new(&parent_folder_name);
                        fs::create_dir_all(parent_path).expect("Failed to create directory");

                        // Create the directory structure within the timestamped parent folder
                        create_directory_structure(&assets, parent_path);
                    }
                    Err(_) => {
                        error!("Error fetching {:#?}, the format is incorrect.", entry.path());
                    }
                };
            } else {
                error!("Skipping file at path {:#?}", path);
            }
        }
    }
}

/// Create the directory structure based on the asset node.
pub fn create_directory_structure(node: &AssetNode, base_path: &Path) {
    let new_path = base_path.join(&node.name);

    match fs::create_dir_all(&new_path) {
        Ok(()) => {
            info!("File path constructed: {}", new_path.to_string_lossy());
        }
        Err(e) => {
            warn!(
                "File path could not be constructed...it probably already exists: {}",
                new_path.to_string_lossy()
            );
            warn!("==> {}", e);
        }
    }

    if let Some(children) = &node.nodes {
        for child in children {
            create_directory_structure(child, &new_path);
        }
    }

    if let Some(files) = &node.files {
        for file_path in files {
            info!("File path: {}", file_path);
            let source_path = Path::new(file_path);
            match source_path.try_exists() {
                Ok(true) | Err(_) => {
                    let dest_path = new_path.join(source_path.file_name().unwrap());
                    fs::copy(source_path, dest_path.clone()).expect("Failed to copy file");
                    info!("Copying {:#?} to {:#?}", source_path, dest_path);
                }
                Ok(false) => {
                    warn!("File path {} does not exist!  Skipping..", file_path);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use std::io::Write;
    use tempfile::tempdir;

    #[test]
    fn test_create_directory_structure() {
        let dir = tempdir().unwrap();
        let base_path = dir.path();

        let file1_path = dir.path().join("file1.txt");
        let mut file1 = File::create(&file1_path).unwrap();
        writeln!(file1, "hello").unwrap();

        let node = AssetNode {
            name: "root".to_string(),
            nodes: Some(vec![AssetNode {
                name: "child".to_string(),
                nodes: None,
                files: Some(vec![file1_path.to_str().unwrap().to_string()]),
            }]),
            files: None,
        };

        create_directory_structure(&node, base_path);

        assert!(base_path.join("root").is_dir());
        assert!(base_path.join("root/child").is_dir());
        assert!(base_path.join("root/child/file1.txt").is_file());
    }

    #[test]
    fn test_process_assets_invalid_dir() {
        let parent_folder_name = tempdir().unwrap();
        process_assets(
            "non_existent_dir".to_string(),
            parent_folder_name.path().to_str().unwrap().to_string(),
        );
        // Should not panic and just log an error.
    }

    #[test]
    fn test_process_assets_empty_json() {
        let asset_dir = tempdir().unwrap();
        let parent_folder_name = tempdir().unwrap();

        let json_path = asset_dir.path().join("assets.json");
        File::create(&json_path).unwrap();

        process_assets(
            asset_dir.path().to_str().unwrap().to_string(),
            parent_folder_name.path().to_str().unwrap().to_string(),
        );
        // Should not panic and just log an error.
    }

    #[test]
    fn test_process_assets_invalid_json() {
        let asset_dir = tempdir().unwrap();
        let parent_folder_name = tempdir().unwrap();

        let json_path = asset_dir.path().join("assets.json");
        let mut json_file = File::create(&json_path).unwrap();
        json_file.write_all(b"{invalid_json}").unwrap();

        process_assets(
            asset_dir.path().to_str().unwrap().to_string(),
            parent_folder_name.path().to_str().unwrap().to_string(),
        );
        // Should not panic and just log an error.
    }

    #[test]
    fn test_create_directory_structure_missing_file() {
        let dir = tempdir().unwrap();
        let base_path = dir.path();

        let node = AssetNode {
            name: "root".to_string(),
            nodes: None,
            files: Some(vec!["non_existent_file.txt".to_string()]),
        };

        create_directory_structure(&node, base_path);

        assert!(base_path.join("root").is_dir());
        assert!(!base_path.join("root/non_existent_file.txt").is_file());
    }

    #[test]
    fn test_process_assets() {
        let asset_dir = tempdir().unwrap();
        let parent_folder_name = tempdir().unwrap();

        let file1_path = asset_dir.path().join("file1.txt");
        let mut file1 = File::create(&file1_path).unwrap();
        writeln!(file1, "hello").unwrap();

        let asset_node = AssetNode {
            name: "root".to_string(),
            nodes: None,
            files: Some(vec![file1_path.to_str().unwrap().to_string()]),
        };

        let json_path = asset_dir.path().join("assets.json");
        let mut json_file = File::create(&json_path).unwrap();
        let json_content = serde_json::to_string(&asset_node).unwrap();
        json_file.write_all(json_content.as_bytes()).unwrap();

        process_assets(
            asset_dir.path().to_str().unwrap().to_string(),
            parent_folder_name.path().to_str().unwrap().to_string(),
        );

        assert!(parent_folder_name.path().join("root").is_dir());
        assert!(parent_folder_name.path().join("root/file1.txt").is_file());
    }
}
