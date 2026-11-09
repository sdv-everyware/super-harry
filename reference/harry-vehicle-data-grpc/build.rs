/*
 * Copyright (C) 2025 The Android Open Source Project
 *
 * Licensed under the Apache License, Version 2.0 (the "License");
 * you may not use this file except in compliance with the License.
 * You may obtain a copy of the License at
 *
 *      http://www.apache.org/licenses/LICENSE-2.0
 *
 * Unless required by applicable law or agreed to in writing, software
 * distributed under the License is distributed on an "AS IS" BASIS,
 * WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
 * See the License for the specific language governing permissions and
 * limitations under the License.
 */

/// This build script compiles the protobuf files for the vehicle data gRPC service.
fn main() -> Result<(), Box<dyn std::error::Error>> {
    tonic_build::configure().compile(
        &[
            "../../service/vehicledata/sdv_vehicledata_catalog_v1/vehicledata.proto",
            "proto/vehicledata_grpc_service.proto",
            "../../service/vehicledata/sdv_vehicledata_catalog_v1/vehicle_tire.proto",
            "../../service/vehicledata/sdv_vehicledata_catalog_v1/driverui.proto",
            // TODO(b/449229272): Remove this service.
            "proto/legacy_vehicledata.proto",
            "proto/debug.proto",
        ],
        &[
            "../../service/vehicledata/sdv_vehicledata_catalog_v1",
            "proto",
            "../../../../../system/software_defined_vehicle/vsidl/language/src/protos",
        ],
    )?;
    Ok(())
}
