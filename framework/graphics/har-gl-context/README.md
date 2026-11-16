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

- `wayland_surface` (Cargo feature `wayland`): `HarWaylandSurfaceContext`, the
  client's side of Wayland zones. The frame goes to a zone of a HAR master over
  Wayland (the C shim in `har-wayland-client`) instead of to a display;
  `zone_input` hands the zone's touches to the app.

- `wayland_bridge` (feature `wayland`): the master's side. A thread that serves
  Wayland clients (the C shim in `har-wayland-server`) and shows each client
  buffer as an external image of its zone's node.

- `direct_rendering::zone_plane` (feature `wayland`): zones on display planes
  of their own, under the dashboard's plane (`BridgeConfig::zone_plane`).

## Building Blocks

These are the pieces that every context kind of this crate is made of, and that new
kinds (for example a context that presents to a compositor) build on.

- **One EGL display per native display** (`egl::display::Display`). EGL hands out one
  EGLDisplay for all openings of a native display and does not count `eglInitialize`
  calls, so the crate keeps one `Arc<Display>` per EGLDisplay handle: opening it again
  shares it, the last user terminates it. `Display::from_ptr` and `from_egl_display`
  wrap a handle that someone else opened, such as the one `Looper::get_egl_display`
  returns: it shares the display if this crate opened it, and otherwise never
  terminates it. Every context without an EGL surface of its own (surfaceless,
  direct rendering, Wayland surface) uses the display's one config
  (`Display::context_config`); a pbuffer context chooses one that has pbuffer
  surfaces.
- **GL entry points** (`load_gl_entry_points`). The `gl` crate keeps its function
  pointers process-wide. They are loaded once, before the first context's first GL
  call, and never again. Contexts call it on creation; code that calls GL needs nothing
  else.
- **Surfaceless context** (`egl::context::SurfacelessContext`). A GLES 3 context with no
  EGL surface on a shared display, current after creation, released and destroyed on
  drop. It has no framebuffer: its owner makes its own.
- **One device per card** (`DefaultHarGlContextFactory::gbm_device`, `SharedGbmDevice`).
  One DRM file descriptor and GBM device per card path, behind one lock, shared by every
  KMS context on the card and by code that commits planes on it.
- **Planes in the KMS flip** (`ScanoutListener`, set with `set_scanout_listener` before
  the display is added). The first KMS context that comes up tells the listener its
  device, CRTC, plane, out fence property, mode size and zpos. Each of its flips then
  takes the listener's lock (before the device lock), lets
  the listener add properties to the atomic request, and tells it the outcome with a
  copy of the out fence (or the retire fence).

## Context Kinds

A context is created from a `HarGlContextId` by `HarGlContextManager`, which asks the
factory the first time an id is used and keeps the context until `remove_context`:

| Id | Context | Draws into |
|---|---|---|
| `DirectRendering` | `HarDirectRenderingContext` | a draw framebuffer, blitted into three scanout buffers flipped with atomic KMS |
| `Pbuffer` | `HarPbufferSurfaceContext` | an EGL pbuffer surface |
| `WaylandSurface` | `HarWaylandSurfaceContext` | a draw framebuffer, blitted into a ring of three GBM dmabufs (or copied into wl_shm buffers) presented to a zone of a HAR master; feature `wayland`, `NotFound` without it |

To add a kind: an id type in `har_platform_api::graphics`, a variant of
`HarGlContextId`, a `GlContextFactory` method (with a default that returns
`GLContextError::NotFound`, so that other factories keep building), and its arm in
`HarGlContextManager`. A kind behind a Cargo feature answers `NotFound` when the feature
is off.

Every kind keeps to the renderer's framebuffer contract: `make_current` binds the one
framebuffer the context draws into and sets the viewport, and that framebuffer never
changes while the context lives. The renderer wraps the framebuffer bound when it is
sized (`Renderer::set_size`) and never asks again; after a resize the looper sizes the
renderer again with the context current. A context that knows its size reports it with
`GLContext::size`.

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
