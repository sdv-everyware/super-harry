# har-layout crate

This crate provides optimized layout functionalities for the High Availability
Renderer (HAR). It is a specialized fork of `dc_layout` that operates directly
on native Rust data structures (`squoosh` crate) instead of Protobuf messages,
reducing conversion overhead.

## Functionality

The `har-layout` crate is responsible for:

- Calculating the position and size of elements in a design using Taffy.
- Managing the layout of views and components.
- Bridging between `squoosh` data structures and the Taffy layout engine.
- Providing a decoupled `LayoutManager` that operates on `squoosh::Layout`.

## Usage

This crate is primarily used internally by `harry` (the HAR reference app) and
other HAR-based renderers for calculating layout during the pre-render pass.

## Dependencies

This crate depends on the following crates:

- `squoosh`: Provides the `Layout` and `Dimension` types used for input.
- `taffy`: Used to perform the layout computation (Flexbox/Grid).
- `dc_bundle`: Used for some legacy type definitions and error handling.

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
