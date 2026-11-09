# Headless Looper

This crate provides a headless implementation of the `Looper` trait for the HAR
(High Availability Renderer) platform. It allows running the display loop and
rendering infrastructure without a physical display, utilizing off-screen
buffers (Pbuffers).

## Purpose

The primary purpose of this crate is to support: * **Testing:** Running graphics
and UI tests in CI/CD environments where no physical display is available. *
**Tooling:** Enabling tools that need to generate screenshots or process frames
without showing them on a screen. * **Headless Execution:** Running applications
or services that utilize the HAR rendering pipeline in a background or
server-like context.

## Features

*   **Headless Rendering:** Uses Pbuffer surfaces for OpenGL contexts, ensuring
    no window system dependency.
*   **Impeller Integration:** Uses `ImpellerRenderer` for high-performance
    rendering.
*   **Multi-Display Support:** Capable of managing and rendering to multiple
    virtual displays simultaneously.
*   **Screenshot Capability:** Implements the `TakeScreenshot` trait, allowing
    the capture of rendered frames.
*   **External Renderers:** Supports registering and managing external renderers
    and scenes.
*   **Message-Based Loop:** Processes `LooperMessage`s to handle rendering
    requests, display updates, and resource management.

## Architecture

The core component is `LooperImpl`, which implements the `Looper` trait defined
in `har-platform-api`.

*   **`LooperImpl`**: Manages the main event loop, handles incoming messages,
    and orchestrates rendering across displays.
*   **`DisplayContext`**: Maintains the state for a single display, including
    its `Renderer`, OpenGL context (via `HarGlContextManager`), and associated
    external renderers.
*   **`ImpellerGLContext`**: Adapts the HAR GL context for use with the Impeller
    renderer.

## Usage

This crate is typically used as a dependency in platform-specific binaries or
tests.

### Example Instantiation

```rust
use har_platform_api::looper::{Looper, LooperOptions, RendererHelper};
use har_platform_api::graphics::Renderer;
use har_platform_api::error::Error;
use har_looper_headless::LooperImpl;
use std::collections::HashMap;

struct MyRendererHelper;
impl RendererHelper for MyRendererHelper {
    fn initialize_renderer(&self, _renderer: &mut dyn Renderer) -> Result<(), Error> {
        Ok(())
    }
}

fn main() -> Result<(), Error> {
    let options = LooperOptions {
        display_id: Some(0.into()),
        display_params: HashMap::new(),
        width: 1920,
        height: 1080,
        dpi: 160.0,
        root_node_id: "#root".to_string(),
        take_screenshots: true,
        driverui_health_node_id: "#health".to_string(),
    };

    let helper = MyRendererHelper;
    // Instantiate the headless looper
    let looper = LooperImpl::new(options, helper)?;

    // Use the looper...
    // looper.start(receiver)?;

    Ok(())
}
```

## Dependencies

*   `har-platform-api`: Core platform definitions and traits.
*   `impeller-renderer`: The rendering engine.
*   `har-gl-context`: OpenGL context management.
*   `display_list`: Display list data structures.

## License

Copyright 2025 The Android Open Source Project

Licensed under the Apache License, Version 2.0 (the "License"); you may not use
this file except in compliance with the License. You may obtain a copy of the
License at

```
 http://www.apache.org/licenses/LICENSE-2.0
```

Unless required by applicable law or agreed to in writing, software distributed
under the License is distributed on an "AS IS" BASIS, WITHOUT WARRANTIES OR
CONDITIONS OF ANY KIND, either express or implied. See the License for the
specific language governing permissions and limitations under the License.
