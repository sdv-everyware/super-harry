# Harry App Utilities

This crate provides utility functions and helper modules specifically for the
`harry-app` reference High Availability Renderer (HAR) application and other HAR
applications built with the Harry framework.

## Overview

`harry-app-utils` consolidates common helper functionalities that are used
within `harry-app`. These utilities bridge different parts of the HAR framework
and simplify common tasks.

## Key Modules

- **`document_loader` Module**: This module contains utilities related to
  loading and processing design documents, especially Figma documents.

  - It provides functions to fetch Figma documents using `figma-utils` or
    `figma_import` capabilities.
  - It handles the parsing and initial processing of `dc_bundle::DcBundle` (the
    format for Figma documents) before they are consumed by the
    `harry::document` module.
  - It includes logic for caching and managing different versions of design
    documents.

- **`layout_helper` Module**: This module provides helper functions for layout
  calculations or manipulations within the context of the Harry framework's
  rendering and UI model.

  - It includes functions to traverse the node tree of a design document.
  - It offers utilities for resolving layout constraints, calculating bounding
    boxes, and applying layout-related customizations.
  - It interacts with the `squoosh` crate for layout-related animations or
    parameter calculations.

## Usage

The `harry-app` crate and other crates within the `reference` or `utils`
directories depend on `harry-app-utils` to leverage these shared
functionalities.

**Examples of Use Cases:**

- **`document_loader`**: The `RendererManager` in `harry-app` (which implements
  `har-platform-api::looper::RendererHelper`) uses `document_loader` to fetch
  and prepare the Figma document (`DcBundle`) that needs to be rendered for a
  particular display.
- **`layout_helper`**: Customizers or presenter logic within `harry-app-core`
  use `layout_helper` utilities to apply dynamic layout changes based on
  application state or to extract specific layout information from a `DcBundle`.

By centralizing these utilities, `harry-app-utils` keeps the main `harry-app`
code cleaner and promotes reuse of common logic across different parts of the
application and across different HAR applications.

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
