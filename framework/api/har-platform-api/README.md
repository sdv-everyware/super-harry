# HAR Platform API

This create contains per-subsystem abstractions required to run a High
Availability Renderer (HAR) on any given platform.

Subsystems are defined as areas of required functionality such as Vehicle Data
(accessing vehicle CAN or VHAL information), providing an application Main Loop,
window, GLES context etc.

In other words, for a given platform to support a High Availability Renderer,
all abstractions must be implemented. Furthermore, the implemented abstractions
must pass tests as defined in the
[`har-platform-tests` crate](../har-platform-tests/README.md).

For example implementations (which may or may not be complete) see:

- [`har-platform-linux`](../har-platform-linux/README.md) Basic linux support.
  Mostly emulated since development linux is not an automotive platform.
- [\`har-platform-android](../har-platform-android/README.md) Native android
  support for use in emulators.

# Structure

## Abstractions

Abstractions are grouped by subsystem.

Note that most abstractions are defined by a rust `trait` which platforms must
satisfy in their implementation.

In addition to a `trait` platform independent structures are provided to pass
data between platforms and a HAR.

### Existing Abstractions.

The following table describes the initial set of defined subsystem abstractions.

| Subsystem    | Location                    | Description                                                                                                                                                                          |
| ------------ | --------------------------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ |
| Vehicle Data | `src/vehicle_data/api.rs`   | Provides HAR with asynchronous access to vehicle data bus data such as CAN, VHAL etc.                                                                                                |
| looper       | `src/looper/api.rs`         | Provides an application windowing, main loop and creation of an OPenGL ES context for rendering.                                                                                     |
| User Input   | `src/user_input/api.rs`     | Provides an abstraction to access platform specific User Input data, including touch events.                                                                                         |
| Tap Handling | `src/user_input/tap.rs`     | Provides a `TapHandler` to detect tap gestures from touch events.                                                                                                                    |
| Audio        | `src/audio/v2/audio_api.rs` | Work ongoing. This abstraction defines an API to configure and play system audio on any given platform.                                                                              |
| Camera       | `src/camera/api.rs`         | Provides configuration and live vehicle camera data for display.                                                                                                                     |
| Commlib      | `src/commlib/api.rs`        | Provides inter-process communication utilities.                                                                                                                                      |
| Tracing      | `src/tracing.rs`            | Provides an abstraction for integrating with tracing/profiling systems.                                                                                                              |
| Test Support | `src/test_support/api.rs`   | Provides platform specific infrastructure to aid in testing such as screenshotting, generating user input events and running vehicle data scenarios. Not meant for production builds |

### Planned Abstractions

The following table details additional subsystem abstractions we plan on
introducing.

| Subsystem           | Location | Description                                                                                                                        |
| ------------------- | -------- | ---------------------------------------------------------------------------------------------------------------------------------- |
| OpenGL              | n/a      | Provides an OpenGL context and a renderer independent API for clients to safety render whatever they like.                         |
| Configuration       | n/a/     | Provides deep read-only configuration data via a key/value lookup.                                                                 |
| Preferences         | n/a      | A persistent read/write store of user preferences and other settings.                                                              |
| Log                 | n/a      | Platform specific logging support. Allows simple or more advanced logging systems for per-platform telemetry and failure analysis. |
| AndroidSystemHealth | n/a      | Provides information regarding associated Android system health such as Android system crashes or hangs.                           |
| DriverUI            | n/a      | Provides information regarding the health of individual Android applications (typically a Cluster UI)                              |
| Disk Cache          | n/a      | Provides a platform independent cache of resources necessary for HAR startup such as cached images, design documents etc.          |

## Additional Structures

This crate also provides a unified `Error` type use across all platform APIs.
See `src/error.rs`

# Current Per-Platform Support

The following table attempts to show current subsystem support per-platform.

This is changing rapidly, but we will make efforts to keep this table
up-to-date.

| Subsystem                                                    | Linux (development)                              | Android (emulator)           | SDVMedia         |
| ------------------------------------------------------------ | ------------------------------------------------ | ---------------------------- | ---------------- |
| Vehicle Data                                                 | Emulated                                         | Emulated                     | lacking          |
| Looper (main loop and low level graphics context management) | Winit+Glutin windowed and Surfman based headless | Android Surfaceflinger based | Linux DRM based  |
| User Input                                                   | Winit based                                      | lacking                      | lacking          |
| Audio                                                        | tinyalsa based                                   | lacking                      | tinyalsa based   |
| Camera                                                       | Linux V4L2 based                                 | Linux V4L2 based             | Linux V4L2 based |
| Test Support                                                 | lacking                                          | lacking                      | lacking          |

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
