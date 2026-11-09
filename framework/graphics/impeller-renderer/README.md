# Impeller Renderer

This crate provides a high-level rendering abstraction using the Impeller
graphics library. It implements the `Renderer` trait defined in
`har-platform-api`, enabling the execution of `DisplayList` drawing commands
onto a target surface.

## Overview

The `impeller-renderer` crate bridges the platform-agnostic `display_list`
commands and the backend-specific `impeller` Rust bindings. It manages the full
lifecycle of the rendering engine, including context creation, resource
management (fonts, images), and the translation of drawing operations into
Impeller API calls.

## Key Components

- **`ImpellerRenderer`**: The concrete implementation of the `Renderer` trait.
  It holds the Impeller `Context`, manages the `Surface` (wrapping an OpenGL
  FBO), and handles resource caches.
- **`Renderer` Trait**: (Defined in `har-platform-api`) The standard interface
  that all HAR renderers must implement. Key methods include:
  - `load_images`: Pre-loads assets from a DesignCompose document.
  - `load_font`: Registers fonts with the typography context.
  - `set_size`: Resizes the surface, often by wrapping the current GL
    framebuffer.
  - `render`: Executes the drawing commands in a `DisplayList`.
  - `load_external_image`: Binds external textures (e.g., EGLImages) for
    zero-copy rendering.
- **`GLContext` Trait**: Defines an abstraction for the underlying OpenGL ES
  context, used to resolve symbols and manage the active context on the thread.

## Rendering Process

1. **Initialization**: An `ImpellerRenderer` is created with a platform-specific
   `GLContext`. It initializes the Impeller engine with an OpenGLES backend.
1. **Resource Loading**: Images and fonts are loaded via `load_images` and
   `load_font`.
1. **Surface Configuration**: `set_size` is called to update the dimensions and
   DPI. Crucially, this method often creates an Impeller `Surface` by wrapping
   the currently bound OpenGL Framebuffer Object (FBO).
1. **Render Pass**: The `render` method receives a `DisplayList`. It iterates
   through the entries, translating them into Impeller draw calls (paths, text,
   images) on the active surface.
1. **External Content**: If the display list contains `ExternalImage`
   references, these are bound to Impeller textures dynamically.

## Features

- `flip-canvas`: When enabled, flips the Y-axis coordinate system to match
  specific platform conventions (often needed when rendering to FBOs vs.
  windows).
- `debug-background`: If enabled, clears the background with a distinct color
  (e.g., hot pink) to help visualize transparency and layout issues.

## Usage

The `impeller-renderer` is a core component of the HAR graphics pipeline,
typically managed by the platform-specific **Looper**.

1. **Origin:** The `harry` framework processes a DesignCompose document and
   application state to generate a backend-agnostic `DisplayList`.
1. **Transport:** This `DisplayList` is passed through the `har-platform-api`
   interfaces to the rendering thread.
1. **Execution:** The Looper invokes the `ImpellerRenderer` (implementing the
   `Renderer` trait) to draw the `DisplayList` onto the target surface.

Partners integrating HAR generally do not instantiate `ImpellerRenderer`
directly. Instead, it is initialized as part of the platform's `LooperImpl`
configuration, serving as the engine that turns high-level UI descriptions into
pixels.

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
