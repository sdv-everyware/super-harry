# Figma Utilities CLI (`figma-utils`)

This crate provides a command-line utility, `fetch-figma-doc`, which acts as a
thin wrapper around the `fetch` tool from the `figma_import` crate (part of the
Automotive Design Compose project). Its purpose is to download a Figma design
document and save it locally as a `.dcd` (DesignCompose Document) file or
another specified format.

## Overview

The `fetch-figma-doc` tool simplifies the process of obtaining Figma documents
for use in the Display Safety HAR (High Availability Renderer) framework. HAR
applications, like `harry-app`, render UIs based on these design documents.

## How it Works

1. **Command-Line Arguments**: The tool takes command-line arguments that are
   defined by `figma_import::tools::fetch::Args`. These typically include:

   - Figma Document ID: The unique identifier of the Figma file to download.
   - Figma API Key: An API access token for the Figma service.
   - Output Path: The local file path where the downloaded document should be
     saved.
   - Other options related to verbosity, specific nodes to include, image scale,
     etc.

1. **Fetching Logic**: It calls the `figma_import::tools::fetch::fetch(args)`
   function, which handles:

   - Communicating with the Figma API.
   - Requesting the specified document and its resources (like images).
   - Processing the Figma data into a `DcBundle` (DesignCompose Bundle) format.
   - Serializing the `DcBundle` and saving it to the specified output file.

## Usage

This tool is typically used by developers or build scripts to update the local
copies of Figma design documents used by `harry-app` or other HAR applications.

**Example (Conceptual Command Line):**

```bash
# API_KEY would be set as an environment variable or passed directly if supported by figma_import
fetch-figma-doc --doc-id <YOUR_FIGMA_DOCUMENT_ID> --output ./my_design.dcd --api-key $FIGMA_API_KEY
```

(The exact command-line arguments and their format are determined by the
`figma_import::tools::fetch::Args` struct, which uses `clap` for parsing.)

Scripts like `scripts/update-cluster-from-figma.sh` in the Display Safety
workspace likely use this `fetch-figma-doc` utility (or directly use
`figma_import::tools::fetch`) to download multiple Figma documents listed in a
configuration file (e.g., `scripts/figma-document-ids.txt`).

## Purpose

By providing a dedicated CLI wrapper, `figma-utils` makes it convenient to
integrate Figma document fetching into the development workflow and build
systems for Display Safety projects. This ensures that applications are always
using the intended versions of the UI designs.

For more details on the underlying fetching mechanism and available arguments,
refer to the documentation of the `figma_import` crate from the
[Automotive Design Compose](https://github.com/google/automotive-design-compose)
project.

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
