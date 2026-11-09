# HAR Graphics Pipeline

This document details the complete graphics pipeline of the High Availability
Renderer (HAR), tracing the flow of data from a Figma design document to the
final pixels displayed on the screen.

## Overview

The HAR graphics pipeline converts high-level UI definitions into low-level
graphics commands and efficiently presents them on hardware displays. It is
designed for automotive safety-critical applications, emphasizing deterministic
rendering, efficient state management, and robust interaction with platform
graphics subsystems (DRM/GBM).

The pipeline can be divided into four main phases:

1. **Pre-Render:** Processing the scene graph, applying customizations, and
   resolving layout.
1. **Command Generation:** Converting the resolved scene graph into a
   backend-agnostic display list.
1. **Rendering:** Executing drawing commands using the Impeller graphics engine.
1. **Presentation:** Managing framebuffers and synchronizing with display
   hardware.

```mermaid
graph TD
    %% Inputs
    Figma[Figma Document]
    Action[Action / App State]

    subgraph Phase1 [Phase 1: Pre-Render]
        direction TB
        Reducer[Reducer]
        UIModel[UI Model]
        Repo[SquooshVariantRepository]
        Squoosh[SquooshView Tree]

        Action --> Reducer
        Reducer --> UIModel
        Figma --> Repo
        Repo -.->|Lazy Load| Squoosh
        UIModel -->|Customize| Squoosh
        Squoosh -->|Layout & Animate| Squoosh
    end

    subgraph Phase2 [Phase 2: Command Gen]
        DL[DisplayList]
        Squoosh -->|generate_dl| DL
    end

    subgraph Phase3 [Phase 3: Rendering]
        Impeller[ImpellerRenderer]
        ExtService[External Service]
        SharedSurf[SharedSurface]

        DL -->|LooperMessage| Impeller
        ExtService -->|Render| SharedSurf
        SharedSurf -->|EGLImage| Impeller
    end

    subgraph Phase4 [Phase 4: Presentation]
        DrawBuf[Draw Buffer FBO]
        RenderBuf[Render Buffer GBM]
        Display[Display Hardware]

        Impeller -->|GL Commands| DrawBuf
        DrawBuf -->|Blit/Resolve| RenderBuf
        RenderBuf -->|DRM Page Flip| Display
    end
```

______________________________________________________________________

## Phase 1: State Management & Pre-Render (Harry & Squoosh)

This phase transforms the static Figma design and dynamic application state into
a fully resolved, in-memory UI tree ready for rendering. It runs on a dedicated
**Reducer Thread**, separate from the main display loop.

### 1.0 DesignCompose Foundation

The HAR pipeline is built upon the **DesignCompose** ecosystem.

- **Source:** The UI is designed in Figma and exported using the DesignCompose
  plugin.
- **Definition:** The output is a `DesignComposeDefinition`, a serialized
  representation of the design (nodes, styles, variants).
- **Data Binding:** The **UI Model** in the application uses procedural macros
  (e.g., `#[Design(node = "#speed")]`) to explicitly bind Rust struct fields to
  specific named nodes in the Figma document. This allows application state to
  automatically drive the properties of the visual elements.

**Key Components:**

- **`Reducer`**: The central event loop processing actions and managing state.
- **`Presenter`**: Bridges application state to the UI model.
- **`UI Model`**: Generates customizations based on the current state.
- **`Squoosh`**: Provides the `SquooshView` data structure and variant
  repository.

### 1.1 The Reducer Loop

The pipeline is driven by **Actions** (e.g., `UpdateVehicleSpeed`,
`ButtonPress`).

1. **Action Processing:** The `Reducer` receives an action and updates the
   **Application State** (the raw data).
1. **Presentation:** The `Presenter` maps the new State into the **UI Model**.
   The UI Model acts as a "View Model," holding data specifically formatted for
   the UI (e.g., formatting "120" speed to a string "120 km/h").
1. **Customization Generation:** The UI Model's `apply` method is called to
   generate a set of **`RenderCustomizations`**. These are explicit instructions
   for modifying the Figma design (e.g., "Set text of node #speed to '120
   km/h'").
1. **`UpdatePolicy` for Optimization:** After each pre-render pass, a
   `UpdatePolicy` value is returned, indicating when the next rendering update
   is required. If no state changes are pending and no animations are running,
   the `UpdatePolicy` will signal that no further updates are immediately
   needed. In such cases, the Reducer will cease generating new display lists,
   preventing unnecessary rendering cycles and conserving resources until a new
   action or event triggers a change.

### 1.2 View Ingestion & Repository Initialization

The pipeline begins with a `DesignComposeDefinition` (the parsed Figma
document).

- **Initial Load:** At startup, the main design (specified by its "root node")
  is converted from the `DesignComposeDefinition` into an initial `SquooshView`
  tree. This is a one-time process.

- **Repository:** The `SquooshVariantRepository` manages reusable component
  variants and the initially loaded views.

- **Lazy Loading:** To minimize startup time and memory usage, *additional*
  views (those not part of the initial root node tree) are "lazy loaded" from
  the document only when they are explicitly referenced and needed by the render
  logic (e.g., during a list customization).

### 1.3 Customization Pass (`perform_overrides`)

The `SquooshView` tree is traversed to apply dynamic application state:

- **Variant Swaps:** Component instances are swapped with specific variants
  (e.g., changing a "Drive Mode" icon from "Sport" to "Eco") based on runtime
  logic.

- **List Expansion:** A single "template" item in Figma is replaced by a dynamic
  list of children. New unique IDs are generated for these children to ensure
  stable identity for animations.

- **Text & Style Overrides:** Text content (e.g., speed value) and styles (e.g.,
  opacity, color) are updated from the application state.

### 1.4 Variable Resolution

Design tokens and variables defined in Figma or locally in the application are
resolved.

- **Binding:** `SquooshView` properties referencing variables (like colors or
  dimensions) are replaced with their concrete values for the current frame.

### 1.5 Layout Computation

- **`DynamicLayout`**: Computes the final position and size (`bounds`) of every
  node in the `SquooshView` tree.

- **Text Layout:** The **`TextHelper`** uses an implementation of the
  **`LayoutHelper`** trait to calculate text metrics, wrapping, and shaping.
  This ensures that text flows correctly within its constraints before
  rendering.

### 1.6 Dials & Gauges (Meter Data)

This is a specialized step for automotive UIs.

- **`MeterData`**: If a node has meter data (defined in Figma), its geometry is
  dynamically altered based on a `meter_value` (e.g., vehicle speed).
  - **Arcs:** The sweep angle is adjusted.
  - **Rotations:** The rotation transform is calculated based on start/end
    angles.
  - **Progress Bars:** The width or height of a rectangle is scaled.

### 1.7 Animation

- **Diffing:** The current `SquooshView` is compared with the
  `previous_squoosh_view` from the `PreRenderCache`.

- **Interpolation:** If properties have changed, `Squoosh` creates interpolators
  to smoothly transition values (opacity, transform, etc.) over time.

______________________________________________________________________

## Phase 2: Command Generation (Harry)

Once the `SquooshView` tree is fully resolved and animated, it is converted into
a linear sequence of drawing commands.

**Key Component:** `DisplayList` Crate

- **`generate_dl`**: This function recursively traverses the `SquooshView` tree.

- **Translation:**

  - **Shapes/Paths:** Converted to `DisplayListEntry` with
    `DisplayListAppearance::Path`, `Rect`, `Arc`, etc.
  - **Text:** Converted via `TextHelper` to text drawing entries.
  - **Transforms/Clips:** Pushed and popped as `PushTransform3D` /
    `PopTransform3D` or `PushClipRegion` / `PopClipRegion` entries to manage the
    drawing state stack.
  - **Masking:** Complex masking logic handles `PushMaskLayer` operations to
    blend layers correctly.

- **Result:** A `Vec<DisplayListEntry>` that describes *what* to draw,
  independent of *how* to draw it.

### 2.1 Handoff to Looper

Once the `DisplayList` is generated, the Reducer wraps it in a `ViewDescriptor`
and sends it via a channel (`LooperMessage`) to the **Looper Thread**. The
Looper is responsible for the actual rendering and display phases, ensuring the
Reducer thread never blocks the graphics pipeline.

______________________________________________________________________

## Phase 3: Rendering (Impeller)

The platform-agnostic `DisplayList` is handed off to the rendering backend,
where abstract commands are translated into GPU instructions.

HAR utilizes **Impeller**, a modern rendering engine originally built for
Flutter. Impeller is designed to solve the problem of shader compilation jank by
pre-compiling a smaller, simpler set of shaders at build time. This approach,
combined with effective batching and a highly optimized backend, delivers:

- **Deterministic Performance:** Virtually eliminating runtime shader
  compilation jank.
- **Fast Startup:** Reduced initialization overhead.
- **Small Footprint:** Compact binary size.

For a deep dive into Impeller's architecture, watch
**[Impeller: The New Rendering Engine for Flutter](https://www.youtube.com/watch?v=vd5NqS01rlA)**.
Although the video discusses Flutter, these core benefits directly empower the
HAR automotive stack.

**Key Components:**

- **`ImpellerRenderer`**: The bridge between the Display List and the graphics
  engine.

- **`Impeller` Rust API**: Safe wrappers around the C++ Impeller library
  (`impeller-rs` & `impeller-rs-bindgen`).

- **`TypographyContext`**: Manages font registration and text shaping.

### 3.1 Initialization & Surface Management

- **Context Creation:** The renderer initializes an `impeller::Context` with an
  OpenGLES backend, passing a callback to resolve GL function pointers from the
  platform's GL context.

- **Wrapped FBO Surface:** Instead of creating its own window, Impeller is
  directed to render into an existing OpenGL Framebuffer Object (FBO) provided
  by Phase 4. This is achieved via `Surface::create_wrapped_fbo`.

### 3.2 Resource Management

- **Images:** Supports standard formats and KTX2 compressed textures. These are
  uploaded to GPU textures and managed by a internal `Resources` struct.

- **Fonts:** TrueType/OpenType fonts are loaded and registered with the
  `TypographyContext` for text rendering.

- **External Images:** Specialized handling for external textures (e.g., camera
  feeds) involves binding EGLImages or external GL textures to Impeller textures
  for zero-copy rendering.

### 3.3 The Render Pass

The `render` loop constructs an **Impeller Display List** using a
`DisplayListBuilder`:

1. **Setup:** Clears the canvas and applies global transforms for DPI scaling
   and Display Rotation (0°, 90°, 180°, 270°).

1. **Command Translation:** Iterates through the input `DisplayListEntry` items:

   - **State:** `save()` and `restore()` are used to push/pop transforms and
     clip regions (Rects, Rounded Rects, Paths).
   - **Primitives:** `Rect` and `RoundedRect` are drawn using standard paint
     operations.
   - **Paths:** Complex vector paths (including Arcs) are built and drawn.
   - **Text:** `Text` and `StyledText` are rendered using the
     `TypographyContext`.
   - **Images:** Standard and External images are drawn via `draw_texture_rect`.

1. **Execution:** The built Impeller display list is submitted to the surface
   via `surface.draw_display_list()`, generating the underlying GL commands.

1. **Swap:** Finally, `swap_buffers()` is called on the underlying context to
   trigger Phase 4.

______________________________________________________________________

## Phase 4: Presentation (Har GL Context)

This final phase handles the interaction with the display hardware to show the
rendered frame. HAR uses a robust **Direct Rendering** path on **AAOS SDV
(Android Automotive)**.

**Key Component:** `HarDirectRenderingContext` (in `har-gl-context`)

### 4.1 Architecture

The presentation layer uses a **Double Buffered** approach with an **Offscreen
Draw Target**:

1. **Draw Buffer:** An offscreen Framebuffer Object (FBO) where Impeller renders
   the scene.

1. **Resolve Buffer (Optional):** Used when required for Multisample
   Anti-Aliasing (MSAA) by the underlying OpenGL ES implementation or
   configuration. In such cases, it serves as an intermediate target to resolve
   the multisampled `Draw Buffer` before blitting to the `Render Buffer`.

1. **Render Buffer:** A generic buffer backed by a **GBM** (Generic Buffer
   Management) object, which corresponds to the "Back Buffer" in traditional
   terms.

1. **Front Buffer:** The GBM buffer currently being scanned out to the display.

### 4.2 The Swap Chain

When `swap_buffers` is called:

1. **Blit:** The content is blitted (copied) from the `Draw Buffer` ->
   (`Resolve Buffer`) -> `Render Buffer`.

1. **Flush & Fence:** `glFlush()` is called, and an
   `EGL_SYNC_NATIVE_FENCE_ANDROID` is created to track GPU completion.

1. **Atomic Commit (Page Flip):**

   - A **DRM Atomic Request** is built to swap the `Render Buffer` to the
     screen.
   - **In-Fence:** The GPU fence FD is passed to DRM, telling the display
     controller: "Don't show this buffer until the GPU is done."
   - **Out-Fence:** A new fence is requested from DRM, which will signal when
     the *previous* buffer (the old Front Buffer) is no longer on screen.
   - The commit is submitted non-blocking.

1. **Wait:** The context stores the **Out-Fence** and waits on it at the start
   of the *next* frame's swap. This ensures we never write to a buffer that is
   still being displayed.

### 4.3 Direct Mode Setting

HAR interacts directly with the kernel via DRM/KMS (Kernel Mode Setting) to
configure the display resolution (`CRTC`, `Connector`, `Mode`) for **AAOS SDV**,
bypassing interactions with window managers like SurfaceFlinger (in specific
configurations), allowing for exclusive and high-priority control of the display
hardware.

______________________________________________________________________

## External Rendering

HAR supports delegating the rendering of specific UI elements (identified by
tags in Figma) to external processes or threads. This is useful for integrating
complex 3D scenes (e.g., an "Ego Car" visualization from engines like **Kanzi**
or **Unity**) or other content that requires a dedicated OpenGL context.

### Key Components

- **`HarExternalRenderContext`**: A dedicated offscreen EGL context for the
  external service.
- **`SurfacePool`**: Manages a set of `LocalSurface` (Texture + EGLImage)
  buffers for double/triple buffering.
- **`SharedSurfaceExternalImage`**: A thread-safe wrapper for passing `EGLImage`
  handles between the external service and the main renderer.

### Workflow

1. **Registration:** The external service starts and registers itself with the
   main **Looper**, identifying which Figma tags (e.g., `#cluster/3d-car`) it
   will render.

1. **Synchronization:** The service waits for `RenderStart` signals from the
   Looper to align its rendering with the main display's VSYNC cycle.

1. **Offscreen Rendering:**

   - The service renders its content (e.g., using standard OpenGL commands) into
     a framebuffer provided by its `SurfacePool`.
   - It calls `swap_buffers` on its context, which rotates the pool and makes
     the completed frame available as a `SharedSurface`.

1. **Handoff:** The `SharedSurface` is wrapped in an `ExternalImage` and sent
   via channel to the Looper.

1. **Composition:** The main **Impeller Renderer** (Phase 3) receives this
   external image. Instead of copying pixel data, it binds the underlying
   `EGLImage` directly to a texture and draws it as part of the main scene,
   achieving zero-copy composition.

______________________________________________________________________

## Development and Testing Platforms (har-platform-linux)

For development and testing purposes, HAR applications can also target standard
Linux desktop environments and headless setups. These platforms are implemented
in the `crates/reference/platforms/har-platform-linux` crate.

Unlike the production AAOS SDV target, these platforms do *not* utilize the
`direct-rendering` subsystem (DRM/GBM) of `har-gl-context` for display output.
Instead, they rely on standard Rust OpenGL crates:

- **Windowed Mode:** Uses `winit` for window management and event loops, and
  `glutin` for creating OpenGL ES contexts and integrating with the windowing
  system.
- **Headless Mode:** Leverages `har-gl-context` to create an **offscreen pbuffer
  context** with the default EGL display. This allows for rendering to an
  offscreen buffer without needing a visible window or direct display hardware
  access, primarily used for automated testing or backend processing.

## License

Copyright 2025 The Android Open Source Project, Inc.

Licensed to the Apache Software Foundation (ASF) under one or more contributor
license agreements. See the NOTICE file distributed with this work for
additional information regarding copyright ownership. The ASF licenses this file
to you under the Apache License, Version 2.0 (the "License"); you may not use
this file except in compliance with the License. You may obtain a copy of the
License at

http://www.apache.org/licenses/LICENSE-2.0

Unless required by applicable law or agreed to in writing, software distributed
under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR
CONDITIONS OF ANY KIND, either express or implied. See the License for the
specific language governing permissions and limitations under the License.
