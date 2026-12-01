# Harry App Core Logic

This crate encapsulates the core application logic, state management, and UI
model definitions for the `harry-app` reference High Availability Renderer (HAR)
application. It is designed to be largely platform-agnostic, with
platform-specific interactions handled by other crates.

## Overview

`harry-app-core` forms the heart of `harry-app`. It defines:

- The main application state (`state::app_state::AppState`).
- Actions that can modify this state (`state::actions`).
- The structure of the UI model (`ui::model`) that is passed to the `harry`
  rendering framework.
- Presenter logic (`ui::presenter`) that transforms the `AppState` into the
  `HarUiModel` expected by the `harry` framework and applies customizations.
- Configuration structures (`configuration::HarryAppOptions`).
- Core logic for handling audio events and other application-level concerns.

## Key Modules

- **`state` Module**: This is central to the crate.

  - `app_state::AppState`: The primary struct holding all runtime state for
    `harry-app`. This includes vehicle data, camera data, UI interaction states,
    timer states, etc.
  - `actions`: Defines enums for `AppActions` (internal state changes) and
    `CustomActions` (platform or service-specific actions). The `harry`
    framework's reducer processes these actions to update `AppState`. It also
    processes vehicle data from the `harry-control-api`.
  - `side_effects`: Defines how changes in `AppState` should trigger
    interactions with the outside world (e.g., sending commands to platform
    services).
  - `ego_car`: Contains state and logic related to the "ego vehicle"
    representation, especially when the `ego-car` feature is enabled for
    external rendering integration.
  - `timer`: Manages timed events or state changes within the application.

- **`ui` Module**:

  - `model::HarAppUiModel`: The struct that implements
    `harry::ui_model::HarUiModel`. This is the data structure that is ultimately
    consumed by the `harry` rendering framework to draw the UI. It also
    implements `customizations::DesignDocument` to apply dynamic UI changes.
  - `presenter::HarAppPresenter`: Responsible for taking the current `AppState`
    and transforming it into an instance of `HarAppUiModel`. It also applies UI
    customizations based on the state.
  - `customizers`: May contain application-specific `Customizer` implementations
    for the `customizations` framework.

- **`configuration` Module**:

  - `HarryAppOptions`: Defines the structure for application configuration,
    typically loaded from a JSON file. This includes display configurations,
    asset paths, feature flags, etc.
  - Functions for finding and loading this configuration.

- **`audio` Module**:

  - `assets`: Defines audio assets used by `harry-app`.
  - `initialization`: Logic for initializing the `AudioManager`.
  - `health_reporting`: (Conditional on `health-monitoring` feature) Sets up
    monitoring for audio playback health.
  - `welcome_chime`: Logic for playing a welcome chime on startup.

- **`user_input` Module**:

  - `touch_handler::AppPointerInputHandler`: Implements the
    `UserInputEventHandler` trait to handle touch and pointer events. It uses
    the `TapHandler` from `har-platform-api` to detect tap gestures and
    translate them into application-specific actions, such as toggling the theme
    or changing modes.

- **`test_log` Module**: Provides utilities for logging during tests.

## Debug Panel & Interactive Development Controls

The High Availability Renderer (HAR) includes an interactive Debug Panel for on-screen inspection, telltale state manipulation, theme switching, and safety monitor visualization.

### Key Features & Controls

1. **Interactive Debug Panel UI**:
   - **Tabs**: Switch between **Theme** controls and **Safety Monitor** diagnostics tabs.
   - **Debug Mode Toggle**: Programmatically toggle debug mode on/off to display element boundaries and layout metadata.
   - **Safety Monitor Outlines**: Toggle rendering of safety monitor bounding boxes and verification outlines.
   - **Theme & Variant Controls**: Directly toggle active themes (Light/Dark) and UI layout variants (Retro, Modern, Compact, Thin).

2. **Telltale Controls & Long-Press Buggy Relocation**:
   - **Telltale Buttons**: On-screen buttons allow toggling individual telltales (e.g. Lowbeam, Hibeam, Seatbelt, Low Tire Pressure, ABS, Airbag, Brake, Traction, Fog Lights, Park Lights).
   - **Long-Press Relocation**: Long-pressing (&ge; 1 second) any telltale button automatically moves the interactive "buggy" vehicle indicator to the bounding box of that telltale.
   - **Short Tap**: Short tapping (&lt; 1 second) toggles the telltale state without relocating the buggy.

3. **"Ignore Incoming Vehicle Data" Mode**:
   - **Functionality**: When enabled via the Debug Panel toggle button, HAR ignores incoming vehicle data streams (speed, gear, telltales) from external HALs, retaining manual Debug Panel overrides for isolated testing.
   - **Local Action Flow**: The on-screen Debug Panel button dispatches `CustomActions::ToggleIgnoreVehicleData` directly within HAR (`touch_handler.rs`), operating completely in-process without requiring network or gRPC calls.

4. **CLI Remote Control (`harry_rpc_client`)**:
   - The `harry_rpc_client` utility supports sending debug commands remotely:
     - Move buggy by coordinates: `harry_rpc_client move-buggy --x 150.0 --y 250.0`
     - Move buggy to telltale by name: `harry_rpc_client move-buggy --name telltale/lowbeam`

## Features

- `health-monitoring`: Enables audio health monitoring features.
- `ego-car`: Enables features related to rendering an externally provided EGL
  image (e.g., for an ADAS representation or 3D map view).
- `use-emulated-camera`: Indicates that the application should use the
  `emulated-camera` crate instead of a real camera HAL.

## Usage

The `harry-app` crate depends heavily on `harry-app-core`. `harry-app`'s
`main.rs` and `services` module orchestrate the creation and interaction of
components defined in `harry-app-core`:

1. `HarryAppOptions` is loaded.
1. `AppState` is initialized.
1. The `HarAppPresenter` is used to generate the `HarAppUiModel` from
   `AppState`.
1. The `harry` framework's reducer thread uses the defined `AppActions` and
   `CustomActions` to update `AppState` based on events or internal logic.
1. The `harry` framework renders the UI based on the `HarAppUiModel` and its
   associated customizations.

By separating this core logic, `harry-app` can more easily adapt to different
platforms (handled by `harry-app-platform-specific`) while keeping its central
application behavior consistent.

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
