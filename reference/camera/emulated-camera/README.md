# Emulated Camera Device for HAR

This crate provides an implementation of the
`har-platform-api::camera::CameraHal` trait that simulates a camera device by
generating a stream of test patterns. It is primarily used for development,
testing, and demonstration purposes when a physical camera is unavailable or
when a predictable video stream is needed.

## Overview

The `emulated-camera` crate allows HAR (High Availability Renderer) applications
to develop and test camera-related features without requiring actual camera
hardware. Instead of capturing live video, it produces a synthetic video stream,
such as the
[SMPTE color bar pattern](https://en.wikipedia.org/wiki/SMPTE_color_bars).

## Key Components

- **`EmulatedCameraHal` (in `implementation` module)**: This is the core struct
  that implements the `har-platform-api::camera::CameraHal` trait.

  - `new(config: CameraConfig)`: Constructor that takes a camera configuration.
  - `get_frame()`: Generates and returns a new video frame (e.g., the next step
    in the color bar animation) as an `ExternalImage`.
  - `get_config()`: Returns the current camera configuration.
  - `set_config()`: Allows changing the camera configuration at runtime (though
    for an emulated camera, this might have limited effect beyond what's set at
    construction).
  - `get_supported_configs()`: Returns a list of supported configurations
    (resolutions, formats) by the emulated camera.

- **`configuration` Module**: Defines structs and enums related to camera
  configuration, such as:

  - `CameraConfig`: Specifies parameters like resolution (width, height), pixel
    format (e.g., RGBA, YUV), and frames per second (FPS).
  - It might also include parameters specific to the test pattern, like the
    speed of a scrolling pattern, which can be controlled via the
    `custom_params` field in `CameraConfig`.

- **Test Pattern Generation**: The `get_frame()` method contains the logic to
  generate the pixel data for the current frame of the test pattern. For the
  SMPTE color bars, this would involve calculating the correct color for each
  pixel based on its position and the current animation state (e.g., scrolling
  position).

  - The crate uses `yuvutils-rs` for YUV color conversions if needed, and `glam`
    for any vector math that might be involved in pattern generation.

## Usage

This crate is typically used in development environments or in test suites for
HAR applications.

1. **Feature Flag**: HAR applications like `harry-app` can enable a feature
   (e.g., `use-emulated-camera`) that directs the `harry-app-platform-specific`
   crate to use `EmulatedCameraHal` as the `CameraHal` implementation.

1. **Instantiation**: The `EmulatedCameraHal` is instantiated, usually with a
   default or desired configuration.

1. **Frame Acquisition**: The HAR application calls `get_frame()` on the
   `EmulatedCameraHal` instance to retrieve video frames, just as it would with
   a real camera HAL.

**Example (Conceptual within `harry-app` when `use-emulated-camera` is
active):**

```rust
// When the camera service is initialized in harry-app:
// let camera_config = CameraConfig { width: 1280, height: 720, ... };
// let camera_hal = Arc::new(Mutex::new(EmulatedCameraHal::new(camera_config)));
// camera_service.set_hal(camera_hal);

// Later, when a frame is needed:
// let frame_result = camera_service.get_camera_hal().lock().unwrap().get_frame();
// if let Ok(Some(external_image)) = frame_result {
//     // Process and display the emulated frame (e.g., the color bars)
// }
```

By providing a predictable and easily configurable video source, the
`emulated-camera` crate significantly aids in the development and verification
of camera display features in HAR applications without the complexities of
dealing with physical hardware.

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
