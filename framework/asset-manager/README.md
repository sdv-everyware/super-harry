# Asset Manager

This crate provides tools and structures for managing application assets in
Display Safety solutions.

## Overview

The `asset-manager` crate is responsible for:

- Defining a configuration structure (`ResourceConfig`) for specifying asset
  files and their organization.
- Processing these configurations to gather and package assets from various
  locations (local filesystem, environment variables).
- Generating a timestamped asset package that can be deployed with the
  application.

## Key Modules

- `asset_manager`: Contains the core logic for processing asset configurations
  and creating asset packages. It includes the `process_assets` function, which
  is the main entry point for asset packaging.
- `resource_config`: Defines the `ResourceConfig` struct, which represents the
  desired folder and file hierarchy for assets. This structure is typically
  deserialized from JSON configuration files.

## Usage

The `asset-manager` is primarily used by the `asset-manager-cli` tool to package
assets during the build process. Developers can also use this crate
programmatically if they need to integrate asset management directly into their
applications or build scripts.

Configuration files (typically JSON) describe the assets to be included, their
source locations (which can be relative paths, absolute paths, or paths
containing environment variables), and the target structure within the asset
package.

Refer to the `asset-manager-cli` crate for an example of how this crate is used
in a command-line interface.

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
