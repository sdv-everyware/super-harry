# Harry Control API

This crate provides APIs for controlling the `harry-app` reference
implementation. It defines the core traits and data structures that allow
external services to send data to `harry-app`. Vehicle data is provided as an
example of data that can be sent.

## Overview

The `harry-control-api` crate provides a generic way to send data to
`harry-app`. It defines:

- Data structures for different types of data, such as vehicle data.
- Traits for services that publish this data to the application.

## Key Modules

- **`vehicle_data`**: Contains example data structures for vehicle data.
- **`server`**: Defines the `DataService` trait for services that provide data
  to the `harry-app`.
- **`lib`**: Defines the `DataCallback` trait, which is implemented by
  `harry-app` to receive data from a `DataService`.
- **`driver_ui`**: Provides an API for controlling the Driver UI.

## Usage

This crate is used by `harry-app` and external services that need to control it.
An external service can implement the `DataService` trait to provide data, and
`harry-app` can implement the `DataCallback` trait to receive that data.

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
