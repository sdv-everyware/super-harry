# Impeller Rust Bindings

This crate is responsible for generating and providing Rust bindings to the
Impeller C++ graphics library. Impeller is a modern rendering engine used by
Flutter.

## Overview

The primary purpose of this crate is to enable Rust code to interoperate with
the Impeller C++ library. It uses `bindgen` in its `build.rs` script to generate
the necessary FFI (Foreign Function Interface) bindings from Impeller's C++
header files.

The generated bindings allow Rust code to:

- Call Impeller C++ functions.
- Use Impeller C++ data structures.
- Interact with the Impeller rendering pipeline from Rust.

## Key Components

- `build.rs`: The cargo build script. It invokes `bindgen` to parse
  Impeller C++ headers and generate the `impeller-bindgen.rs` file in the
  `OUT_DIR`.
- `Android.bp`: The Android build file for this crate.  Functionally performs
  tasks as the build.rs and Cargo.toml, but for the soong build system.
- `src/lib.rs`: This file includes the auto-generated bindings from
  `impeller-bindgen.rs`. It also provides some helper implementations (e.g.,
  `From` traits, constructor-like functions) for commonly used Impeller types
  like `ImpellerColor`, `ImpellerMatrix`, and `ImpellerFontWeight` to make them
  more ergonomic to use from Rust.

## Usage

This crate is a dependency for other crates in the Display Safety project that
need to interact directly with the Impeller rendering engine, such as the
`impeller` crate (which provides a higher-level Rust API over these raw
bindings) and `impeller-renderer`.

When this crate is built, the `build.rs` script automatically generates the FFI
bindings. Other crates can then use the types and functions exposed by
`impeller-rs-bindgen` to communicate with the underlying C++ Impeller library.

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
