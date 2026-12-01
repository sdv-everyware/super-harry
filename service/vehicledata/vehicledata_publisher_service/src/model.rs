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

use harry_vehicle_data_grpc::vehicledata::Gear;
use harry_vehicle_data_grpc::vehicledata_grpc_service::{
    PublishCurrentGearRequest, PublishEngineRpmRequest, PublishRangeRemainingRequest,
    PublishTelltaleStatusRequest, PublishTirePressureRequest, PublishVehicleSpeedRequest,
};
use oem_harry_vehicle_messages_catalog_v1::vehicle_tire::TirePressure;

use oem_harry_vehicle_messages_catalog_v1::vehicledata::CurrentGear;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::EngineRpm;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::RangeRemaining;
use oem_harry_vehicle_messages_catalog_v1::vehicledata::VehicleSpeed;

use thiserror::Error;

use oem_harry_vehicle_messages_catalog_v1::vehicledata::TellTaleStatus;
use tracing::instrument;

#[derive(Error, Debug)]
pub enum Error {
    #[error("Error parsing the request {0}")]
    Protocol(String),
    #[error("Cannot deliver the request {0}")]
    Internal(String),
}

/// Converts the GRPC PublishCurrentGearRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn current_gear_request_to_message(
    req: PublishCurrentGearRequest,
) -> Result<CurrentGear, Error> {
    let gear = req
        .gear
        .gear
        .enum_value()
        .map_err(|err| Error::Protocol(format!("Cannot map to gear {:?}", err)))?;

    let mut message = CurrentGear::new();
    message.gear = match gear {
        Gear::P => oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear::P,
        Gear::R => oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear::R,
        Gear::N => oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear::N,
        Gear::D => oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear::D,
    }
    .into();
    Ok(message)
}

/// Converts the GRPC PublishVehicleSpeedRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn vehicle_speed_request_to_message(
    req: PublishVehicleSpeedRequest,
) -> Result<(String, VehicleSpeed), Error> {
    let topic = req.topic.clone();

    let mut message = VehicleSpeed::new();
    message.speed = req.speed.speed;
    message.precise_speed = req.speed.precise_speed;
    Ok((topic, message))
}

/// Converts the GRPC PublishTelltaleStatusRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn telltale_status_request_to_message(
    req: PublishTelltaleStatusRequest,
) -> Result<(String, TellTaleStatus), Error> {
    let variant = req.topic.clone();

    let mut message = TellTaleStatus::new();
    message.alert = req.status.alert;
    Ok((variant, message))
}

/// Converts the GRPC PublishTirePressureRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn tire_pressure_request_to_message(
    req: PublishTirePressureRequest,
) -> Result<(String, TirePressure), Error> {
    let topic = req.topic.clone();
    let mut message = TirePressure::new();
    message.pressure = req.pressure.pressure;
    Ok((topic, message))
}

/// Converts the GRPC PublishEngineRpmRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn engine_rpm_request_to_message(req: PublishEngineRpmRequest) -> Result<EngineRpm, Error> {
    let mut message = EngineRpm::new();
    message.rpm = req.rpm.rpm;
    Ok(message)
}

/// Converts the GRPC PublishRangeRemainingRequest to an SDV Data tunnel message.
#[instrument(skip_all)]
pub fn range_remaining_request_to_message(
    request: PublishRangeRemainingRequest,
) -> Result<(String, RangeRemaining), Error> {
    let topic = request.topic.clone();
    let req_status = request
        .status
        .0
        .ok_or_else(|| Error::Protocol("No status present in request".to_string()))?;

    let mut message = RangeRemaining::new();
    message.remaining_range = req_status.remaining_range;

    Ok((topic, message))
}

#[cfg(test)]
mod tests {
    use super::*;
    use harry_vehicle_data_grpc::vehicledata::CurrentGear as GrpcCurrentGear;
    use harry_vehicle_data_grpc::vehicledata::Gear as GrpcGear;
    use harry_vehicle_data_grpc::vehicledata::VehicleSpeed as GrpcVehicleSpeed;

    #[test]
    fn test_vehicle_speed_request_to_message() {
        let mut req = PublishVehicleSpeedRequest::new();
        let mut speed_msg = GrpcVehicleSpeed::new();
        speed_msg.speed = 100;
        speed_msg.precise_speed = 100.5;
        req.speed = protobuf::MessageField::some(speed_msg);
        req.topic = "VEHICLE_SPEED".to_string();

        let (topic, msg) = vehicle_speed_request_to_message(req).unwrap();
        assert_eq!(topic, "VEHICLE_SPEED");
        assert_eq!(msg.speed, 100);
        assert_eq!(msg.precise_speed, 100.5);
    }

    #[test]
    fn test_current_gear_request_to_message() {
        let mut req = PublishCurrentGearRequest::new();
        let mut gear_msg = GrpcCurrentGear::new();
        gear_msg.gear = protobuf::EnumOrUnknown::new(GrpcGear::D);
        req.gear = protobuf::MessageField::some(gear_msg);

        let msg = current_gear_request_to_message(req).unwrap();
        // Check field value using the consolidated OEM catalog
        assert_eq!(
            msg.gear.enum_value().unwrap(),
            oem_harry_vehicle_messages_catalog_v1::vehicledata::Gear::D
        );
    }
}
