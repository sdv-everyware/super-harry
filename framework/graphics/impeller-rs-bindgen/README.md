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

- `build.rs`: This build script is crucial. It invokes `bindgen` to parse
  Impeller C++ headers and generate the `impeller-bindgen.rs` file in the
  `OUT_DIR`.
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

**Note on `gclient` and Flutter sources:** While this crate itself focuses on
binding generation, it's important to note that it will almost always be used
with a prebuilt header and `.so` package. These packages are automatically
downloaded by the `build.rs` script, and there will be no need for checking out
source code. The original README content (preserved below for reference if
needed for Flutter engine setup) detailed steps for setting up `gclient`. This
was a prerequisite for having the Impeller C++ headers available for `bindgen`
to process, but is not needed for the typical use case of this crate.

### Original gclient Setup Notes (for Flutter Engine Checkout)


# gclient

Gclient is necessary to update the flutter source packages.

In order to get gclient, depot_tools will need to be installed.

1. Clone the depot_tools repository
   `git clone https://chromium.googlesource.com/chromium/tools/depot_tools.git`

1. Add depot_tools to the front of your PATH (you will probably want to put this
   in your ~/.bashrc or ~/.zshrc).

   Assuming you cloned depot_tools to /path/to/depot_tools:

   `export PATH=/path/to/depot_tools:$PATH`

1. Run `cipd auth-login` and follow the steps to log into the cipd repository.
   This is needed for gclient to be able to download some Flutter dependencies.

1. When building Impeller for QNX, the build.rs script will perform the
   remaining setup for gclient.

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
