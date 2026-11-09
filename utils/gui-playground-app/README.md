# GUI Playground Application for HAR

This application, `gui-playground-app`, serves as a sandbox and experimentation
environment for developers working with the HAR (High Availability Renderer)
framework, particularly `harry`. It allows for testing new features, UI
components, animations, and interactions in a relatively isolated and simplified
setting, without the dependencies on full vehicle systems or specific hardware.

## Overview

The `gui-playground-app` is structured similarly to `harry-app` but is intended
to be more flexible and easier to modify for quick experiments. It uses the
`harry` framework for rendering and incorporates a state management loop to
drive UI changes.

Key goals of this app include:

- Providing a space to test individual UI elements or complex scenes designed in
  Figma.
- Experimenting with animations, customizers, and state transitions.
- Serving as a potential starting point or template for new `harry`-based
  applications.
- Debugging and understanding the behavior of different HAR framework
  components.

## Key Components

- **`main.rs`**: The application entry point.

  - Initializes logging, tracing (if enabled), and performance monitoring.
  - Parses command-line arguments (`config::get_commandline_args()`) for Figma
    document paths, data paths, and display configurations.
  - Sets up the application state (`state::State`), which includes scenes
    (`state::Scene` like `BeforeWelcome`, `Closed`, `Focus`, `Open`) and vehicle
    gear state (`state::Gear`).
  - Initializes the UI model (`ui_model::UiModel`), which also loads and manages
    images (`images::load_images`).
  - Creates a `harry::reducer::DefaultReducer` to manage state updates based on
    custom actions (`actions::PlaygroundAction`).
  - Sets up a platform looper (`create_looper()`) via
    `harry-app-platform-specific`.
  - Loads a Figma document using
    `harry_app_utils::document_loader::LocalDiskFigmaLoader`.
  - Includes an animation loop (in a separate thread) that cycles through
    different scenes and gear states by sending `PlaygroundAction`s.

- **`config` Module**: Manages command-line arguments (`clap`) and display
  configurations.

- **`state` Module (`State`, `Scene`, `Gear`)**: Defines the
  application-specific state, focusing on different UI scenes and a simulated
  gear state to drive UI changes.

- **`actions` Module (`PlaygroundAction`, `PlaygroundEvents`)**: Defines custom
  actions for this playground (e.g., `StartScene`, `SwitchGear`) and potential
  side-effect events.

- **`ui_model::UiModel`**: Implements `harry::ui_model::HarUiModel` and
  `customizations::DesignDocument`. This struct represents the UI to be
  rendered, populated based on the current `Scene` and `Gear` from the `State`.

- **`presenter::UiModelPresenter`**: Transforms the `state::State` into the
  `ui_model::UiModel` and applies necessary customizations.

- **`images` Module**: Handles loading of image assets that might be used by the
  playground UI, storing them in a map accessible by the `UiModel`.

- **`resource_loader::ResourceManager`**: Implements
  `har-platform-api::looper::RendererHelper` for loading Figma documents.

- **`ui_event_listener::UiListener`**: Handles basic UI events.

## How it Works

1. The application starts, loads its configuration, and the specified Figma
   document.
1. It initializes the HAR framework components (looper, reducer, presenter).
1. A background thread begins to periodically send `PlaygroundAction`s to the
   reducer. These actions cycle through different predefined `Scene`s (e.g.,
   `BeforeWelcome`, `Open`, `Focus`, `Closed`) and `Gear` states (P, R, N, D).
1. The reducer processes these actions, updating the main `State`.
1. The `UiModelPresenter` observes changes in `State` and updates the `UiModel`
   accordingly. This might involve changing which parts of the Figma document
   are visible, what text is displayed, or what images are shown.
1. The `harry` framework renders the `UiModel` to the screen.
1. This results in an animated sequence showcasing different UI states and
   transitions defined in the loaded Figma document.

## Usage

This application is typically run on a development machine (Linux by default).

```bash
# Build and run with Cargo, as usual.
# You will likely need to provide a Figma document ID (or path to a .dcd file)
# and a path to a directory containing any referenced assets (like images).

cargo run --package gui-playground-app -- --help # To see available command-line options

# Example with hypothetical arguments:
cargo run --package gui-playground-app -- \
    --document-id "my_playground_figma_doc" \
    --data-path "./playground_assets" \
    # --display-config "./path/to/display_config.json" # Optional
```

The application will then display the UI from the Figma document, cycling
through the predefined scenes and gear states to demonstrate different visual
appearances and transitions.

## Purpose

The `gui-playground-app` is a valuable tool for developers to:

- Quickly prototype and iterate on UI designs and interactions within the HAR
  framework.
- Test new `harry` features or `customizations` in a controlled environment.
- Understand how state changes drive UI updates in a `harry`-based application.
- Experiment with different Figma document structures and features.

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
