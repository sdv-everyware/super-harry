# Dials & Gauges Test App for HAR (`gauge-test`)

This application serves as a dedicated testbed and demonstration for rendering
UI elements, specifically dials and gauges, designed with the Design Compose
Dials & Gauges Figma plugin. It uses the HAR (High Availability Renderer)
framework for rendering but runs a simplified application logic focused on
driving and testing these specific UI components.

## Overview

The `gauge-test` app is designed to:

- Load a specific Figma document (`.dcf` file) that contains various dial and
  gauge designs.
- Utilize the `harry` framework for rendering these designs using Impeller.
- Implement a simple state management and action loop to animate or change the
  values displayed by the gauges (e.g., sweep a speedometer needle, update a
  fuel gauge level).
- Provide a focused environment for verifying the visual correctness,
  performance, and behavior of these complex UI elements when rendered by HAR.

## Key Components

- **`main.rs`**: The application entry point.

  - Initializes logging (`SimpleLogger`, `log-panics`).
  - Parses command-line arguments (`config::get_commandline_args()`) which
    include paths to Figma documents/data and display configuration.
  - Sets up the main application state (`state::State`).
  - Initializes the UI model (`ui_model::UiModel`) which will be rendered.
  - Creates a `harry::reducer::DefaultReducer` to manage state updates based on
    actions.
  - Defines custom actions (`actions::TestAction`, e.g., `SetMeterValue`) to
    control gauge values.
  - Sets up a platform looper (`create_looper()`) via
    `harry-app-platform-specific` for rendering.
  - Uses `harry_app_utils::document_loader::LocalDiskFigmaLoader` to load the
    specified Figma document.
  - Includes a simple animation loop (in a separate thread) that periodically
    sends `TestAction::SetMeterValue` actions to demonstrate dynamic gauge
    updates.
  - Handles UI events via `ui_event_listener::UiListener`.

- **`config` Module**: Manages command-line argument parsing (using `clap`) and
  loading of display configurations.

- **`state::State`**: Defines the application state, which likely includes the
  current values for the gauges being tested.

- **`actions` Module (`TestAction`, `TestEvent`)**: Defines custom actions
  specific to this test app (like `SetMeterValue`) and events that might be
  generated as side effects.

- **`ui_model::UiModel`**: Implements `harry::ui_model::HarUiModel` and
  `customizations::DesignDocument`. This struct represents the UI to be
  rendered, tailored for the dials and gauges Figma document.

- **`presenter::UiModelPresenter`**: Transforms the `state::State` into the
  `ui_model::UiModel` and applies necessary customizations for rendering.

- **`resource_loader::ResourceManager`**: Implements
  `har-platform-api::looper::RendererHelper` for loading resources (Figma
  documents) needed by the looper.

- **`ui_event_listener::UiListener`**: Handles basic UI events, potentially
  allowing for interaction or cancellation.

## How it Works

1. The application starts and loads its configuration, including the path to the
   Figma document containing dial and gauge designs.
1. It initializes the HAR framework components: a platform looper, a state
   reducer, and the UI model presenter.
1. The specified Figma document is loaded.
1. A separate thread starts sending a sequence of `TestAction::SetMeterValue`
   actions with varying values (0.0 to 100.0 and back) to the reducer at
   intervals.
1. The reducer processes these actions, updating the `state::State`.
1. The `UiModelPresenter` converts the updated `State` into a `UiModel`.
1. The `harry` framework renders the `UiModel` (which includes the dials and
   gauges) to the screen via the platform looper.
1. This results in an animation of the gauges sweeping through their range of
   values.

## Usage

This application is typically run on a development machine (Linux by default,
due to `harry-app-platform-specific` defaulting to `windowed`) to test specific
`.dcf` files designed with dials and gauges.

```bash
# Ensure you have a `.dcf` file with dials/gauges
# and a display configuration JSON if needed.

cargo run --package gauge-test -- --document-id <YOUR_DIALS_FIGMA_DOC_ID_OR_PATH_TO_DCF> --data-path <PATH_TO_DIR_CONTAINING_DCF_IF_NOT_ABSOLUTE>

# Example with hypothetical arguments:
cargo run --package gauge-test -- \
    --document-id "my_dials_and_gauges" \
    --data-path "./test_assets/figma_docs" \
    --display-config "./test_assets/single_display_config.json"
```

The application will then display the rendered gauges, animating their values.

## Purpose

The `gauge-test` app provides a focused environment for:

- Verifying the rendering accuracy of complex vector graphics like dials and
  gauges from `.dcd` files in the HAR/Impeller pipeline.
- Verifying the rendering accuracy of complex vector graphics like dials and
  gauges from `.dcf` files in the HAR/Impeller pipeline.
- Testing the performance of rendering these elements.
- Debugging issues related to customizers or animations specific to such
  components.
- Serving as an example of how to drive a HAR UI with custom application logic
  and actions.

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
