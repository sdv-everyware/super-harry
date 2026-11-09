# HARRY: A High Availability Renderer Development Framework

Harry is a framework designed to facilitate the development of High Availability
Renderer (HAR) applications. It provides a modular architecture and reusable
components to simplify the creation of robust and platform-agnostic rendering
solutions.

## Core Concepts

Harry revolves around a few key concepts that drive its deterministic rendering
loop:

- **DesignCompose Integration:** Applications are built on top of
  `DesignComposeDefinition` files exported from Figma. The framework resolves
  this static design against dynamic application state.
- **State Management (Reducer Pattern):**
  - **Actions:** Discrete events (e.g., `UpdateSpeed`, `Touch`) that drive
    change.
  - **Reducer:** A pure function running on a dedicated thread that applies
    Actions to the Application State.
  - **Presenter & UI Model:** The `Presenter` maps raw Application State into a
    `UI Model`. This model uses procedural macros to bind data directly to named
    nodes in the Figma design (e.g., `#[Design(node = "#speed")]`), generating
    `RenderCustomizations`.
- **Pre-Render Pipeline:** A multi-pass process that transforms the
  DesignCompose document into a backend-agnostic `DisplayList`.
- **Optimization (UpdatePolicy):** The pipeline only renders when necessary. If
  no Actions mutate state and no Animations are running, the `UpdatePolicy`
  halts display list generation to conserve resources.
- **Platform Abstraction:** Relies on `har-platform-api` for vehicle data,
  audio, and input, ensuring the core logic remains portable.

## The Pre-Render Pipeline

The `pre_renderer` module orchestrates the transformation from a static
design to a dynamic frame:

1. **Ingestion:** The `SquooshVariantRepository` manages the component variants
   defined in Figma.
1. **Customization:** The `UI Model` applies overrides (text, style, variant
   swaps) to the in-memory `SquooshView` tree.
1. **Variable Resolution:** Design tokens (colors, dimensions) are resolved.
1. **Layout:** `DynamicLayout` and `TextHelper` compute the final bounds of
   every node.
1. **Meter Data:** "Dials & Gauges" logic dynamically alters geometry (arcs,
   rotations) based on values (e.g., speed).
1. **Animation:** `Squoosh` interpolates properties between frames.
1. **Command Generation:** The fully resolved tree is converted into a linear
   `DisplayList` for the renderer.

## Key Modules

The `harry` crate is organized into several modules, each responsible for a
specific aspect of the framework:

- `state`: Defines the application's state structure and manages state
  transitions.
- `reducer`: Implements the reducer pattern for handling actions and updating
  the state.
- `side_effects`: Manages side effects and interactions with external services.
- `presentation`: Handles the rendering of the UI based on the current state.
- `document`: Provides functionality for loading and processing design
  documents.
- `ui_model`: Defines the structure and components of the UI model.
- `vehicle_data`: Integrates with the `har-platform-api` to access vehicle data.
- `camera_data`: Manages camera data and integrates with the `har-platform-api`.
- `design_tokens_and_variables`: Handles the resolution and application of
  design tokens and variables from Figma documents.
- `pre_renderer`: Orchestrates the transformation from a design document and
  customizations into a renderable display list, including overrides, layout,
  animation, and command generation.
- `splash`: Manages the splash screen displayed during application startup.
- `text_helper`: Provides utility functions for text layout and rendering.
- `heartbeat_event_source`: Generates periodic heartbeat events for maintaining
  application responsiveness.
- `error`: Defines error types used within the Harry framework.

## Usage

Harry is intended to be used as a foundational framework for building HAR
applications. Developers can leverage its components and abstractions to create
custom rendering solutions tailored to their specific needs.

For a reference example of how to use the Harry framework, see the
[`harry-app`](../../reference/harry-app/README.md) High Availability Renderer
application.

## License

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
