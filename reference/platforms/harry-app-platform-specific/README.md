# Harry App Platform Specifics

This crate acts as a conditional compilation bridge to select the appropriate
platform-specific implementation (e.g., Linux, Android) for the `harry-app`
reference application. It uses Cargo features to determine which underlying
platform crate (`har-platform-linux` or `har-platform-android`) should be used.

## Overview

The primary purpose of `harry-app-platform-specific` is to abstract away the
choice of the concrete platform implementation from the main `harry-app` code.
This is achieved by re-exporting the selected platform's modules and providing
factory functions that instantiate platform-specific components.

When `harry-app` is built, it enables one of the features defined in this crate
(e.g., `windowed` for Linux windowed, or `sharedlib-looper` for
Android shared library mode). This crate then uses `#[cfg]` attributes to
conditionally compile and re-export the correct platform implementation under a
common alias (typically `har_platform`).

## Key Components

- **Conditional Re-exports**: Based on the active Cargo feature, this crate
  re-exports one of the following as `har_platform`:

  - `har_platform_linux` (when `windowed` or `headless` features are enabled)
  - `har_platform_android` (when `sharedlib-looper` or `sdv` features are
    enabled)

- **`create_looper<FactoryType: RendererHelper + 'static>(...)` Function**: This
  factory function creates and returns an instance of the platform-specific
  looper (`har_platform::looper::LooperImpl`). The `harry-app` calls this
  function to get its main event loop and rendering context manager, without
  needing to know which specific platform is being targeted at compile time.

- **`init_tracing()` Function**: This function initializes the platform-specific
  tracing system by calling `har_platform::tracing::Tracing::new().init()`. This
  allows `harry-app` to set up tracing in a platform-agnostic way.

## Features

This crate defines several features that control which platform implementation
is selected:

- `windowed`: Selects `har-platform-linux` for windowed desktop Linux.
- `headless`: Selects `har-platform-linux` for headless Linux (e.g., direct
  rendering without X11).
- `tracing`: (Often used in conjunction with `windowed` or `headless`) Enables
  tracing features within `har-platform-linux`.
- `sharedlib-looper`: Selects `har-platform-android` for use with a shared
  library looper (Android overlay rendering).
- `sdv`: Selects `har-platform-android` configured for SDV (Software Defined
  Vehicle) environments.
- `tracing-android`: (Often used with `sharedlib-looper` or `sdv`) Enables
  tracing features within `har-platform-android`.

A compile error is triggered if none of these platform specialization features
are selected, ensuring that a valid platform target is always chosen.

This crate is a key piece in achieving platform portability for `harry-app`,
allowing the main application code to remain largely unchanged while targeting
different operating systems and rendering environments.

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
