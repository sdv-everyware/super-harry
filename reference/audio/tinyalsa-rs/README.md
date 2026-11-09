# TinyAlsa RS - Rust Bindings for TinyALSA

This crate provides thin, low-level Rust FFI (Foreign Function Interface)
bindings for the TinyALSA library. TinyALSA is a small library to interface with
ALSA (Advanced Linux Sound Architecture) in the Linux kernel, commonly used on
Android and other embedded Linux systems for audio input/output.

## Overview

`tinyalsa-rs` uses `bindgen` in its `build.rs` script to automatically generate
Rust bindings from the TinyALSA C header files (e.g., `tinyalsa/asoundlib.h`).
This allows Rust code to directly call TinyALSA C functions and use its data
structures.

The generated bindings are included into `src/lib.rs` via
`include!(concat!(env!("OUT_DIR"), "/tinyalsa.rs"));`.

## Key Components

- **Generated Bindings (`tinyalsa.rs` in `OUT_DIR`)**: Contains the raw Rust FFI
  declarations for TinyALSA functions (like `pcm_open`, `pcm_writei`,
  `pcm_close`, `mixer_open`, `mixer_get_ctl_by_name`, etc.) and C structs/enums
  (like `struct pcm_config`, `struct mixer`).
- **`build.rs`**: The build script that invokes `bindgen` to parse TinyALSA C
  headers and generate the Rust bindings. It also handles linking against the
  `libtinyalsa` shared or static library.
- **`src/lib.rs`**: Includes the generated bindings and re-exports them, making
  them available to other Rust crates.

## Usage

This crate is typically used as a dependency by higher-level audio abstraction
crates, such as `tinyalsa-audio`, which provide a safer and more idiomatic Rust
API over these raw bindings.

Direct usage might look like this (conceptual):

```rust
// Conceptual example - actual usage would involve more error handling and setup
use tinyalsa_rs; // Assuming functions and types are re-exported

// let card = 0;
// let device = 0;
// let config = tinyalsa_rs::pcm_config {
//     channels: 2,
//     rate: 48000,
//     period_size: 1024,
//     period_count: 4,
//     format: tinyalsa_rs::PCM_FORMAT_S16_LE,
//     // ... other fields
// };

// unsafe {
//     let pcm = tinyalsa_rs::pcm_open(card, device, tinyalsa_rs::PCM_OUT as u32, &config);
//     if !pcm.is_null() {
//         // let buffer: [i16; 2048] = ...;
//         // tinyalsa_rs::pcm_writei(pcm, buffer.as_ptr() as *const std::ffi::c_void, tinyalsa_rs::pcm_frames_to_bytes(pcm, 1024) as u32);
//         // tinyalsa_rs::pcm_close(pcm);
//     }
// }
```

This crate is essential for enabling Rust applications to perform audio playback
and capture on systems where TinyALSA is the primary interface to the audio
hardware.

For more information about TinyALSA itself, see the
[official TinyALSA documentation](https://android.googlesource.com/platform/external/tinyalsa_new/).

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
