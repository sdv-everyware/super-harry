# Asset Manager CLI

This crate provides a command-line interface (CLI) tool for packaging
application assets for Display Safety solutions. It utilizes the `asset-manager`
crate to process configuration files and generate a structured asset package.

## Overview

The Asset Manager CLI tool takes a directory of JSON configuration files as
input. These JSON files define the desired hierarchy of folders and files for
the application's assets. The tool processes these configurations, resolves file
paths (which can be relative, absolute, or include environment variables), and
copies the specified assets into a timestamped output directory.

This packaged asset folder is then typically bundled with the application for
deployment.

## How it Works

1. **Input**: The CLI tool is given a path to a folder containing JSON
   configuration files.

   - Each JSON file should conform to the `AssetNode` structure defined in the
     `asset-manager` crate (see `asset_manager::AssetNode`). This structure
     describes a list of items, where each item can be a file to copy or a
     directory to create, along with source and destination paths.

1. **Processing**: The tool invokes
   `asset_manager::asset_manager::process_assets()` with the input configuration
   folder and an output folder name.

   - The `asset-manager` library reads and parses all JSON files in the input
     folder.
   - It resolves the source paths of all specified assets.
   - It creates the defined directory structure in the output folder.
   - It copies the asset files to their respective locations within this output
     structure.

1. **Output**: A new directory is created (by default, timestamped like
   `assets_YYYY-MM-DD-HHMMSS`, or a custom name if specified via the `-o`
   option). This directory contains all the processed assets, organized as
   defined in the input JSON configurations.

## Command-Line Arguments

The tool accepts the following command-line arguments:

- **`-b <config-folder>`** or **`--build <config-folder>`**: (Required)
  Specifies the path to the input folder containing the JSON asset configuration
  files.
- **`-o <output-folder-name>`** or **`--output <output-folder-name>`**:
  (Optional) Specifies the name for the output folder where the generated asset
  package will be placed. If not provided, a timestamped name (e.g.,
  `assets_2024-05-22-153000`) is used.

## Usage Example

```bash
# Process asset configurations from './my_app_asset_configs' and output to a timestamped folder
asset-manager-cli -b ./my_app_asset_configs

# Process asset configurations and output to a folder named 'packaged_assets'
asset-manager-cli -b ./my_app_asset_configs -o packaged_assets
```

## Purpose

This CLI tool provides a standardized way to collect and package all necessary
application assets (images, fonts, configuration files, design documents,
localization files, etc.) into a deployable unit. This is crucial for ensuring
that HAR applications have all their required resources available at runtime,
especially in embedded environments.

License
-------

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License");
you may not use this file except in compliance with the License.
You may obtain a copy of the License at

     http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software
distributed under the License is distributed on an "AS IS" BASIS,
WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
See the License for the specific language governing permissions and
limitations under the License.
