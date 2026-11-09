# HAR Log

This crate provides a cross-platform logging implementation for HAR (High
Availability Renderer) applications. It is designed to be used with the `log`
crate and provides a unified logging interface for different platforms.

## Overview

The `har-log` crate uses `android_logger` on Android and `env_logger` on other
platforms. It also supports `sdv_tracing` for Soong builds on Android. The
`init_logger` function can be used to initialize the logger with a given tag.

## Usage

In your application, you can initialize the logger and use the `log` macros to
log messages:

```rust
fn main() {
    har-log::init_logger("my_app");
    log::info!("This is an info log!");
    log::warn!("This is a warning log!");
    log::error!("This is an error log!");
}
```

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
