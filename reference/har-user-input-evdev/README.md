# HAR User Input evdev

This crate provides a basic `evdev`-based input handler implementation for the
HAR User Input Platform Abstraction Layer (PAL). It is responsible for reading
raw input events from Linux's `evdev` interface and translating them into
`UserInputEvent`s that the HAR framework can understand.

## Features

- Handles keyboard, mouse, and touch events.
- Supports both single-touch and multi-touch devices.
- Translates raw `evdev` events into `UserInputEvent`s.

## Usage

This crate is not intended to be used directly by applications. Instead, it is
used by the `har-platform-linux` crate to provide user input functionality on
Linux systems.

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
