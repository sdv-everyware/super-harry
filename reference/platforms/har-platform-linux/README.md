# Linux Platform Implementation for HAR

This crate provides the Linux-specific implementation of the High Availability
Renderer (HAR) platform abstractions defined in the `har-platform-api` crate. It
is primarily intended for development, testing, and demonstration purposes on
standard Linux desktop environments, as these are not typically automotive-grade
real-time systems.

## Overview

`har-platform-linux` enables HAR applications like `harry-app` to run on a Linux
host by providing concrete implementations for the necessary platform services.
Since Linux desktop environments differ significantly from embedded automotive
targets, some functionalities are emulated or use desktop-specific libraries.

Key areas of implementation include:

- **Looper/Graphics**: Manages window creation, an event loop, and GLES context
  setup. It supports both windowed (using Winit and Glutin) and headless (using
  `har-gl-context` for offscreen rendering with a pbuffer context and the
  default EGL display) modes.
- **Audio**: Implements audio playback, typically using `tinyalsa-audio` for
  ALSA-based audio.
- **Camera**: Provides camera data, often using V4L2 (`v4l2r` crate) to access
  webcams or emulated video devices.
- **Vehicle Data**: Emulates vehicle data access, as a standard Linux desktop
  doesn't have a direct connection to a vehicle bus. It uses
  `vehicle-data-scripts` for scripted scenarios.
- **User Input**: (Primarily in windowed mode) Handles keyboard and mouse input
  via Winit.
- **Tracing**: Integrates with Perfetto for system tracing when the `tracing`
  feature is enabled.
- **Test Support**: Provides utilities for testing on Linux if the
  `platform-test-support` feature is enabled.

## Key Modules

- **`looper`**: Implements `har-platform-api::looper::PlatformLooper`.
  - **Windowed Mode** (enabled by `windowed` feature): Uses `winit` for window
    management and event loop, and `glutin` for EGL context creation and
    integration with Winit.
  - **Headless Mode** (enabled by `headless` feature or when `windowed` is not
    active): Uses `har-gl-context` which can leverage EGL with GBM/DRM for
    offscreen rendering or rendering to a direct display without a full
    windowing system.
    - In this mode, a pbuffer context with the default EGL display is used for
      offscreen rendering.
- **`audio`**: Implements `har-platform-api::audio::v2::AudioApiFactory` using
  `tinyalsa-audio` for ALSA interaction.
- **`camera`**: Implements `har-platform-api::camera::CameraHal` using `v4l2r`
  for V4L2 camera access.
- **`vehicle_data`**: Implements
  `har-platform-api::vehicle_data::VehicleDataHal`, providing emulated vehicle
  data, potentially using `vehicle-data-scripts`.
- **`tracing`**: (Conditional on `target_os = "linux"` and `tracing` feature)
  Provides integration with Perfetto via `tracing-perfetto`.
- **`test_support`**: (Conditional on `platform-test-support` feature)
  Implements platform-specific testing utilities for Linux.

## Features

- `windowed` (default): Enables windowed mode using Winit and Glutin.
- `headless`: Enables headless rendering mode, using `har-gl-context` with a
  pbuffer context and the default EGL display.
- `platform-test-support`: Enables test-specific functionalities.
- `memory-profile`: Enables memory profiling capabilities, possibly using the
  `memory-stats` crate.
- `tracing`: Enables integration with the Perfetto tracing system.

## Usage

This crate is primarily used during development and testing of HAR applications.
It allows developers to run and debug their applications on their Linux
workstations before deploying to an embedded target.

When `harry-app` or other HAR applications are compiled for a generic Linux
target, this crate provides the necessary runtime environment.

For example, to run `harry-app` in windowed mode on Linux:
`cargo run --bin harry-app --features harry-windowed`

To run in headless mode:
`cargo run --bin harry-app --features harry-headless --no-default-features`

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
