# List Test Application for HAR

This application, `list-test-app`, serves as a testing and demonstration
environment for list management within the HAR (High Availability Renderer)
framework. It specifically showcases the `PrioritySet` data structure for
managing ordered lists of telltales (warnings and alerts) with different
priorities.

## Overview

The `list-test-app` provides a visual interface to interact with multiple lists
of telltales. Users can add telltales to different lists, and the application
demonstrates how the `PrioritySet` maintains the order of these telltales based
on their priority (Alerts > Warnings) and insertion time.

Key goals of this app include:

- Demonstrating the usage of `PrioritySet` for managing prioritized lists.
- Providing a visual tool for testing and debugging list behaviors in `harry`.
- Serving as an example for creating applications with interactive lists.

## Key Components

- **`main.rs`**: The application entry point.

  - Initializes the HAR framework, including the looper, reducer, and presenter.
  - Sets up the application `State`, which contains multiple `PrioritySet` lists
    for telltales.
  - Loads a Figma document that defines the UI for the application.

- **`state.rs`**: Defines the application state, including:

  - `Telltale` enum: Represents either a `Warning` or an `Alert` with an
    associated timestamp. The `Ord` implementation for `Telltale` defines the
    priority logic.
  - `State` struct: Holds the `PrioritySet` lists and the list of available
    telltales.

- **`priority_set.rs`**: Contains the implementation of the `PrioritySet`, a
  fixed-size, ordered set that prioritizes items based on the `Ord` trait.

- **`actions.rs`**: Defines the `TelltaleAction` enum, which represents user
  actions like adding a telltale to a list or resetting all lists.

- **`ui_model.rs`**: Defines the `UiModel` which represents the Figma document's
  customizable elements. This includes the lists of telltales and the buttons
  for adding new telltales.

- **`presenter.rs`**: The `UiModelPresenter` transforms the application `State`
  into the `UiModel`, updating the UI based on the current state of the telltale
  lists.

## How it Works

1. The application starts and loads the specified Figma document.
1. The UI displays several lists and corresponding "Add" buttons.
1. When the user clicks an "Add" button, a `TelltaleAction::AddTelltale` action
   is sent to the reducer.
1. The reducer updates the application `State` by adding a new telltale to the
   corresponding `PrioritySet` list.
1. The `PrioritySet` automatically sorts the telltales, with Alerts having
   higher priority than Warnings. If two telltales have the same type, the one
   added more recently has a higher priority.
1. The `UiModelPresenter` updates the `UiModel` to reflect the new state of the
   lists.
1. The `harry` framework renders the updated `UiModel` to the screen, showing
   the newly added telltale in the correct position in the list.

## Usage

This application is typically run on a development machine (Linux by default).

```bash
# Build and run with Cargo.
cargo run --package list-test-app
```

The application will then display the UI from the Figma document, allowing you
to interact with the telltale lists.

## Purpose

The `list-test-app` is a valuable tool for developers to:

- Understand and test the behavior of the `PrioritySet` data structure.
- Prototype and iterate on UI designs that involve prioritized lists.
- Learn how to build interactive applications with the HAR framework.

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
