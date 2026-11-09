# SDV Vehicle Data Catalog V1

This module defines the vehicle data catalog for Har.

## Description
It contains the VSIDL (Vehicle Signal Interface Definition Language) and Protocol Buffer definitions for Har vehicle messages. It generates the `liboem_harry_vehicle_messages_catalog_v1` Rust library and corresponding Java libraries used throughout the system.

## Code Generation
To generate the code from the VSIDL definitions, use the following commands:

```bash
croot packages/services/display_safety/service/vehicledata
vsidlc --catalog-path ./sdv_vehicledata_catalog_v1/ --output-path ./generated_v1/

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
