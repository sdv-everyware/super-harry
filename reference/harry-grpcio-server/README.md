# Harry gRPCio Server

This crate provides a `grpcio`-based gRPC server for the `harry-app` reference
implementation. It is used to create a gRPC server that handles vehicle data and
Driver UI control.

## Overview

The `harry-grpcio-server` crate provides a `HarGrpcioServer` that can be used to
create a gRPC server that listens on a set of ports and serves multiple
services. The server is built on top of the `grpcio` crate.

## Key Components

### Services

- **`VehicleDataGrpcioService`**: An implementation of the `SdvVehicleDataGrpc`
  trait that handles vehicle data requests.
- **`LegacyVehicleDataGrpcioService`**: An implementation of the legacy
  `VehicleDataService` trait that handles vehicle data requests from older
  clients.
- **`DriverUiGrpcioService`**: An implementation of the `DriverUi` trait that
  handles requests to control the Driver UI.

### Server

- **`HarGrpcioServer`**: A builder for a gRPC server that can host the above
  services.

### Clients

The crate also provides several clients for interacting with the services:

- **`VehicleDataGrpcClient`**: A client for the `SdvVehicleDataGrpc` service.
- **`DriverUiClient`**: A client for the `DriverUi` service.
- **`CombinedVehicleDataClient`**: A client that can interact with both the
  current and legacy vehicle data services.

## Usage

This crate is used by the `harry-app` to create a gRPC server that receives
vehicle data and Driver UI commands. The `HarGrpcioServer` is used to configure
and create the server.

The clients can be used in other applications or utilities to send data to the
`harry-app`. For an example of how to use the clients, see the
`harry-rpc-client` utility.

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
