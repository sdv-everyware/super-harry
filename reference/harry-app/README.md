# `harry-app`: A Native High Availability Renderer Reference Implementation

`harry-app` serves as a reference implementation and demonstration of a High
Availability Renderer (HAR) application built using the `harry` framework and
other components from the Display Safety workspace. It showcases how to
integrate various platform services (graphics, audio, input, vehicle data,
camera) to create a functional HAR application.

For detailed information regarding **building and running `harry-app` on
different platforms** (Linux, Android), please refer to the
[**workspace root README.md**](../../README.md).

## Overview

This application demonstrates:

- **Multi-platform Support**: Built to run on Linux and Android (emulator/SDV)
  using the `harry-app-platform-specific` crate to switch between platform
  backends.
- **Core HAR Loop**: Implements the main application loop, including state
  management, rendering, and event handling based on the `harry` framework.
- **Service Integration**: Initializes and uses various services such as:
  - Performance Monitoring (`monitoring` crate)
  - Audio Playback (`har-audio` crate)
  - Vehicle Data HAL (`har-platform-api`)
  - Camera HAL (`har-platform-api`)
  - Internationalization (`harry-app-i18n`)
- **Configuration**: Loads application and display configurations (e.g., from
  JSON files via `resource_manager`).
- **Figma Document Rendering**: Loads and renders UI designs from Figma
  documents.
- **Safety-Critical Rendering Concepts**: While a reference app, it's built with
  the principles of safety-critical display rendering in mind.

## Key Modules and Functionality within `harry-app`

- **`main.rs`**: The main entry point of the application.

  - Initializes logging, tracing, and performance monitoring.
  - Parses command-line arguments (`cmdline` module) and loads application
    configuration (`config_defaults`, `harry_app_core::configuration`).
  - Sets up communication channels (Rust MPSC) for different application threads
    (looper, reducer).
  - Initializes platform-specific components (looper, tracing) via
    `harry-app-platform-specific`.
  - Initializes core services (`services` module), including the UI model, state
    reducer, side effect handlers, audio manager, camera service, and vehicle
    data service.
  - Manages the splash screen and document loading (`resources` module,
    `harry::splash`).
  - Starts the main platform looper which drives rendering and UI events.

- **`services` Module**: Encapsulates the initialization and management of
  various background services and application components like the UI model,
  reducer thread, side effects thread, audio manager, etc.

- **`harry-app-core` (Separate Crate)**: Contains the core application logic,
  state definition (`state::app_state`), actions (`state::actions`), UI model
  (`ui::model`), and presenter logic (`ui::presenter`) that is largely
  platform-agnostic. `harry-app` uses this crate extensively.

- **`events` Module (`AppUiEventListener`)**: Handles UI events received from
  the platform looper (e.g., touch, keyboard) and translates them into `Actions`
  to be processed by the reducer.

- **`key_input` Module**: (Often enabled with `developer-mode` feature) Provides
  a mechanism to map keyboard input to vehicle data changes for debugging and
  development (e.g., simulating gear shifts).

- **`config_defaults` Module**: Provides default paths and constants for
  configuration files and resources.

- **`resources` Module (`RendererManager`)**: Implements
  `har-platform-api::looper::RendererHelper`, responsible for loading rendering
  resources like Figma documents and images.

- **`logger` Module**: Sets up application logging.

- **`performance_logger` Module**: Logs performance metrics collected by the
  `HarPerformanceMonitor`.

- **`vehicle_data` & `camera_data` Modules**: Contain logic for interacting with
  the respective HALs and integrating their data into the application state.

- **`external_render_service` Module** (Conditional, e.g., `ego-car` feature):
  Manages rendering of externally provided EGL images, often used for
  integrating content from other processes (like an Android application
  rendering a rearview camera).

- **`compiler-main.rs` (Separate Binary)**: A utility, likely for pre-processing
  or compiling design documents or safety-critical assets, separate from the
  main runtime application.

## Features

`harry-app` uses a rich set of Cargo features to control its build configuration
for different platforms and development scenarios:

- **Platform Selection**: `harry-windowed`, `harry-headless` (for Linux),
  `harry-android`, `harry-sdv`.
- **Development/Debug**: `developer-mode` (enables debug UIs, keyboard
  shortcuts), `emulate-driverui-connection`, `flip-canvas`.
- **Functionality**: `grpc` (for vehicle data gRPC service), `driverui-grpc`
  (for DriverUI gRPC service), `ego-car` (enables external EGL image rendering),
  `health-monitoring`, `use-emulated-camera`, `use-emulated-vehicle-data`.
- **Tracing**: `harry-tracing` (platform-agnostic tracing setup).

This application serves as a comprehensive example of how to build a
sophisticated, multi-platform HAR application using the Display Safety toolkit.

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
