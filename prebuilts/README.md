# Display Safety Prebuilts

This directory contains prebuilt binaries and libraries for the Display Safety project, specifically focusing on the Impeller rendering engine.

## Contents

*   **impeller/**: Contains the prebuilt `impeller_sdk.zip` archives for various architectures (arm, arm64, x86, x86_64) and host linux. These zips contain the `libimpeller.so` shared library.
*   **Android.bp**: Defines the build rules to extract `libimpeller.so` from the appropriate zip file based on the target architecture and expose it as a prebuilt shared library (`libimpeller`).
*   **impeller-rs-bindgen/**: Contains the definition for generating raw Rust bindings to the Impeller C++ API using `bindgen`.
*   **impeller-rs-bindgen-wrapper/**: Contains the Rust crate that wraps the generated bindings, providing the `impeller_rs_bindgen` library for use by other Rust modules.

## Usage

The `libimpeller` module defined here allows other components in the Android build system to depend on the Impeller rendering engine without building it from source. The Rust bindings facilitate interaction with this library from Rust code.
