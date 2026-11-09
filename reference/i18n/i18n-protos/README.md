# i18n Protos (Internationalization Protocol Buffers)

This crate defines Protocol Buffer (protobuf) messages for internationalization
(i18n) data used within the High Availability Renderer (HAR) framework. It also
includes generated Rust code from these protobuf definitions.

## Overview

`i18n-protos` serves as the data interchange format for localized resources. It
uses protobuf for a language-neutral, platform-neutral, extensible mechanism for
serializing structured data related to locales and their corresponding
translated strings or other resources.

## Key Components

- **`.proto` Files (Not directly in this crate's `src`, but used by
  `build.rs`)**: These files define the structure of the i18n messages. A
  typical message might be `LocaleResources`, which could contain a map of
  resource IDs to their localized string values for a particular locale.

  - Example `locale_resources.proto` (conceptual):
    ```protobuf
    syntax = "proto3";

    package locale_resources;

    message LocaleResourceMap {
      map<string, string> resources = 1; // resource_key -> localized_string
    }

    message LocaleResources {
      string locale_tag = 1; // e.g., "en-US", "fr-CA"
      LocaleResourceMap localized_strings = 2;
      // Could also include other types of localized resources like images, sounds, etc.
    }
    ```

- **`build.rs` Script**: This build script uses `prost-build` (or a similar
  protobuf codegen tool for Rust) to compile the `.proto` files into Rust source
  code. The generated Rust code provides structs and enums corresponding to the
  protobuf messages, along with methods for serialization and deserialization.

- **Generated Rust Code (e.g., `locale_resources.rs` in `OUT_DIR`)**: This code
  is included into `src/lib.rs` via
  `include!(concat!(env!("OUT_DIR"), "/locale_resources.rs"));`.

  - It defines Rust structs like `LocaleResourceMap` and `LocaleResources` that
    mirror the protobuf message definitions.

- **`serialization` Module**: This module likely provides helper functions or
  traits for serializing `LocaleResources` instances into a binary format (e.g.,
  for storage or transmission) and deserializing them back into Rust structs.

## Usage

This crate is used by:

- **Localization Tools/Pipelines**: Tools that process source translation files
  (e.g., XLIFF, Android XML resources) would convert them into `LocaleResources`
  protobuf messages and serialize them. These serialized files are then packaged
  with the application.
- **`harry-app-i18n` Crate**: This crate would depend on `i18n-protos` to
  deserialize the `LocaleResources` data at runtime and use it to provide
  localized content to the application via the `LocalizedContentProvider` trait.
- **Other components needing structured i18n data**: Any part of the HAR
  framework that needs to work with a standardized, serializable format for
  locale-specific resources.

**Conceptual Workflow:**

1. Translations are managed (e.g., in XML, XLIFF, or a Translation Management
   System).
1. A build-time tool converts these translations into `.bin` files containing
   serialized `LocaleResources` protobuf messages for each supported locale.
1. At runtime, `harry-app-i18n` loads the appropriate `.bin` file for the
   current locale.
1. It deserializes the data into a `LocaleResources` Rust struct (defined by
   this `i18n-protos` crate).
1. The `LocalizedContentProvider` then uses this struct to look up localized
   strings by their resource ID.

By using Protocol Buffers, `i18n-protos` ensures that localization data is
handled in a robust, efficient, and versionable way across different parts of
the Display Safety ecosystem.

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
