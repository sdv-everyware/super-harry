# External Image

This crate defines a structure and associated error type for representing
external images within the Display Safety framework.

## Overview

The `external-image` crate provides a simple way to encapsulate image data that
originates from sources external to the main application, such as images
received from platform services or loaded from hardware buffers.

## Key Components

- `ExternalImage`: A struct that holds the raw pixel data, dimensions (width and
  height), and potentially other metadata about an external image. This allows
  different parts of the rendering pipeline to work with a common image
  representation.
- `Error`: An enum defining potential errors that can occur when dealing with
  external images, such as issues with data conversion or unsupported formats.

## Usage

This crate is typically used by platform-specific graphics backends or image
loading utilities to convert platform-native image representations into a
standardized `ExternalImage` format that can be consumed by the rendering engine
(e.g., Impeller).

For example, a camera HAL (Hardware Abstraction Layer) implementation might
convert camera frames into `ExternalImage` instances before passing them to the
HAR (High Availability Renderer) for display.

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
