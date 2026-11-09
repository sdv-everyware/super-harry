# har-gl-context: OpenGL ES Context Management for HAR

This crate provides platform-specific implementations for managing OpenGL ES
(GLES) contexts within the High Availability Renderer (HAR) framework. It is
responsible for abstracting low-level graphics API interactions, particularly
for direct display output on automotive targets and for offscreen rendering.

## Overview

The `har-gl-context` crate serves as the bridge between HAR's rendering engine
(Impeller) and the underlying graphics hardware or display server. It primarily
focuses on:

- **Direct Rendering:** Connecting an OpenGL ES context directly to a physical
  display using kernel-level interfaces (DRM/GBM) for production AAOS SDV
  targets.
- **External Rendering:** Enabling offscreen rendering in dedicated contexts and
  sharing the results (via EGLImages) with the main HAR renderer for
  composition.
- **EGL Abstraction:** Providing a consistent API for EGL display and context
  management across different hardware configurations.

## Key Modules

- `direct_rendering`: Implements `HarDirectRenderingContext`, which is crucial
  for production AAOS SDV targets.

  - **Architecture:** Uses a double-buffered approach with an offscreen draw
    target, an optional resolve buffer for MSAA, a render buffer (GBM-backed),
    and a front buffer.
  - **Swap Chain:** Manages buffer swaps via `glBlitFramebuffer`, `glFlush()`,
    and robust fence-based synchronization (`EGL_SYNC_NATIVE_FENCE_ANDROID`) to
    track GPU completion.
  - **Atomic Commit (Page Flip):** Leverages DRM Atomic Mode Setting to schedule
    page flips, using in-fences and out-fences for precise synchronization with
    the display hardware.
  - **Direct Mode Setting:** Interacts directly with DRM/KMS to configure
    display resolution (`CRTC`, `Connector`, `Mode`), bypassing higher-level
    window managers for exclusive control.

- `external_render_context`: Provides `HarExternalRenderContext` for offscreen
  rendering and `EGLImage` sharing.

  - **`HarExternalRenderContext`**: Creates and manages an offscreen EGL context
    dedicated to external rendering services.
  - **`ExternalScene`**: Represents a specific render target within the external
    context, associated with a Figma tag.
  - **`SurfacePool`**: Manages a pool of `LocalSurface` (OpenGL ES texture +
    EGLImage) buffers for double/triple buffering, facilitating efficient
    exchange of rendered frames.
  - **`SharedSurfaceExternalImage`**: A thread-safe wrapper for passing
    `EGLImage` handles between the external rendering service and the main HAR
    renderer, enabling zero-copy composition.

- `egl`: Offers core abstractions for `EGLDisplay` and `EGLContext` creation and
  management, centralizing common EGL operations.

- `pbuffer_surface`: Used for creating offscreen rendering surfaces backed by
  EGL pbuffers, often employed in headless environments for testing or batch
  processing where a physical display is not available.

## Running Examples (Development/Testing)

This crate includes examples demonstrating various rendering configurations. For
more detailed architectural documentation, refer to the main
[`HAR Graphics Pipeline`](../graphics/README.md) document.

NOTE: Make sure you have the NDK compilers on your path (or update
`$DS_ROOT/.cargo/config.toml`).

```sh
export PATH=${PATH}:${ANDROID_NDK_HOME}/toolchains/llvm/prebuilt/linux-x86_64/bin
```

### SDVM

1. Make sure SDVM is compiled including `libgbm`, `libdrm`, `libegl`.
1. Navigate to `display-safety/crates/framework/graphics/har-gl-context`
   directory and execute
   `cargo build --example render-animation --target=aarch64-linux-android`
1. Copy the binary from
   `display-safety/target/aarch64-linux-android/debug/examples/render-animation`
   to device and execute it.

### Cuttlefish

1. Make sure SDVM is compiled including `libgbm`, `libdrm`, `libegl` (and `cf`
   target).
1. Navigate to `display-safety/crates/framework/graphics/har-gl-context`
   directory and execute
   `cargo build --example render-animation --target=x86_64-linux-android`
1. Copy the binary from
   `display-safety/target/x86_64-linux-android/debug/examples/render-animation`
   to device and execute it.

#### Sample commands to run multi-display sample

Run SDVM + Cuttlefish with multiple displays:

```sh
# Build and run SDVM CF target (from udc-swcar-dev repo root)
source build/envsetup.sh && lunch sdv_media_cf-trunk-userdebug && m -j

# Start CVD with 2 displays (of specified dimensions)
cvd start --guest_enforce_security=false --display0=width=1080,height=600 --display1=width=1920,height=1080
```

Build and run Harry Sample binary:

```sh
# Set DS_ROOT to the checked out display-safety git repository
cd $DS_ROOT/crates/framework/graphics/har-gl-context

# Build a sample binary
cargo build --target=x86_64-linux-android --example render-multi-display

adb root

# Push libgbm.so as it's not included per default in SDVM, and push sample binary.
adb push $DS_ROOT/crates/framework/graphics/har-gl-context/lib/x86_64-linux-android/libgbm.so /data/local/tmp
adb push $DS_ROOT/target/x86_64-linux-android/debug/examples/render-multi-display /data/local/tmp

# Start the sample binary
adb shell "LD_LIBRARY_PATH=/data/local/tmp /data/local/tmp/render-multi-display"
```

See the running Cuttlefish UI in `https://localhost:8443/`

### gLinux

1. Running any process with DRM writes while there's an active X session will
   fail with `PermissionDenied`
1. Open virtual terminal console `CTRL + ALT + F6` (NOTE: to return to X session
   after running, use `CTRL + ALT + F1`)
1. Sign in and navigate to the crate `/crates/har-graphics`
1. Execute `cargo run --example render-minimal`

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
