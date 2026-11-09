# Harry Tonic Server

This crate provides a `tonic`-based gRPC server for the `harry-app` reference
implementation. It is used to create a gRPC server that handles vehicle data.

## Overview

The `harry-tonic-server` crate provides a `TonicVehicleDataServer` that can be
used to create a gRPC server that listens on a set of ports and serves the
vehicle data service. The server is built on top of the `tonic` crate.

This server supports two gRPC services:

- **`SdvVehicleDataGrpc`**: The current vehicle data service.
- **`VehicleDataService`**: A legacy vehicle data service that is used to
  support older clients.

## Key Components

- **`TonicVehicleDataServer`**: A builder for a gRPC server that handles vehicle
  data.
- **`VehicleDataService`**: An implementation of the `SdvVehicleDataGrpc` trait
  that handles vehicle data requests.
- **`LegacyVehicleDataService`**: An implementation of the `VehicleDataService`
  trait that handles legacy vehicle data requests.

## Usage

This crate is used by the `harry-app` to create a gRPC server that receives
vehicle data. The `TonicVehicleDataServer` is used to configure and create the
server, and the `VehicleDataService` and `LegacyVehicleDataService` are used to
handle the incoming requests.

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
