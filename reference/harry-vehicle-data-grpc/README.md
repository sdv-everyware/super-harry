# Harry Vehicle Data gRPC

This crate contains the generated gRPC code from the vehicle data proto files.
It defines the gRPC services and messages for vehicle data, and it includes both
a current and a legacy version of the API.

## Overview

The `harry-vehicle-data-grpc` crate provides the following gRPC services:

- **`SdvVehicleDataGrpc`**: The current vehicle data service.
- **`VehicleDataService`**: A legacy vehicle data service that is used to
  support older clients.
- **`DriverUi`**: A service for controlling the Driver UI.

The crate also defines the messages used by these services, such as
`VehicleSpeed`, `TelltaleStatus`, and `CurrentGear`.

## Usage

This crate is used by the `harry-app` and other services that need to interact
with the vehicle data gRPC services. The generated code in this crate is used to
create clients and servers for these services.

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
