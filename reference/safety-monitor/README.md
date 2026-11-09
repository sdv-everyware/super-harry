# Safety Monitor

The Safety Monitor is a Rust-based service responsible for monitoring the state of the system to ensure display safety compliance.

## Overview
This component runs as a standalone binary (`har_safety_monitor`) and interacts with the rest of the system via gRPC and direct service calls. It is designed to validate that the displayed content matches the expected safety-critical state.

## Features
- **Vehicle Data Monitoring**: Connects to vehicle data sources via `harry_vehicle_data_grpc`.
- **Screen Capture**: Uses `har_screencap` to capture the current display output for verification.
- **Safety Logic**: Implements core safety checks using `harry_app_core` and `harry_control_api`.
- **gRPC Server**: Hosts a gRPC server for external communication and control.

## Dependencies
- `libhar_screencap`: For screen capture capabilities.
- `libharry_vehicle_data_grpc`: For vehicle data access.
- `libharry_app_core`: For shared application logic and state definitions.
- `libharry_control_api`: For control interface definitions.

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