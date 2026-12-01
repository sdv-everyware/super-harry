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

use grpcio::{RpcContext, UnarySink};
use harry_vehicle_data_grpc::vehicledata_grpc_service::*;
use harry_vehicle_data_grpc::vehicledata_grpc_service_grpc::*;

use crate::model::current_gear_request_to_message;
use crate::model::engine_rpm_request_to_message;
use crate::model::range_remaining_request_to_message;
use crate::model::telltale_status_request_to_message;
use crate::model::tire_pressure_request_to_message;
use crate::model::vehicle_speed_request_to_message;
use crate::model::Error;
use crate::HarryVehicleDataPublishers;
use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishRangeRemainingRequest;
use log::error;
use log::trace;
use log::warn;
use std::sync::Arc;
use tracing::instrument;

/// Implements a GRPC server and publishes all incoming requests as topics to the SDV Data Tunnel.
#[derive(Clone)]
pub struct VehicleDataGrpcServer {
    service: Arc<HarryVehicleDataPublishers>,
}

impl SdvVehicleDataGrpc for VehicleDataGrpcServer {
    #[instrument(skip_all)]
    fn publish_vehicle_speed(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishVehicleSpeedRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_vehicle_speed {:?}", req);
        let service = self.service.clone();
        match vehicle_speed_request_to_message(req) {
            Ok((status, message)) => ctx.spawn(async move {
                service.vehicle_speed_publish(status, message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }

    #[instrument(skip_all)]
    fn publish_telltale_status(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishTelltaleStatusRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_telltale_status {:?}", req);
        let service = self.service.clone();

        match telltale_status_request_to_message(req) {
            Ok((status, message)) => ctx.spawn(async move {
                service.tell_tale_status_publish(status, message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }

    #[instrument(skip_all)]
    fn publish_current_gear(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishCurrentGearRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_current_gear {:?}", req);
        let service = self.service.clone();

        match current_gear_request_to_message(req) {
            Ok(message) => ctx.spawn(async move {
                service.current_gear_publish(message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }

    #[instrument(skip_all)]
    fn publish_tire_pressure(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishTirePressureRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_tire_pressure {:?}", req);
        let service = self.service.clone();

        match tire_pressure_request_to_message(req) {
            Ok((location, message)) => ctx.spawn(async move {
                service.tire_pressure_publish(location, message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }

    #[instrument(skip_all)]
    fn publish_engine_rpm(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishEngineRpmRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_engine_rpm {:?}", req);
        let service = self.service.clone();

        match engine_rpm_request_to_message(req) {
            Ok(message) => ctx.spawn(async move {
                service.engine_rpm_publish(message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }

    #[instrument(skip_all)]
    fn publish_range_remaining(
        &mut self,
        ctx: RpcContext<'_>,
        req: PublishRangeRemainingRequest,
        sink: UnarySink<PublishVehicleDataResponse>,
    ) {
        trace!("publish_range_remaining {:?}", req);
        let service = self.service.clone();

        match range_remaining_request_to_message(req) {
            Ok((topic, message)) => ctx.spawn(async move {
                service.range_remaining_publish(topic, message).await;
                Self::send_response(sink, Self::convert_result_to_status(Ok(())))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC response: {:?}", err));
            }),
            Err(err) => ctx.spawn(async move {
                let err_msg = format!("Error converting GRPC message: {:?}", err);
                Self::send_response(sink, Self::convert_result_to_status(Err(err_msg)))
                    .await
                    .unwrap_or_else(|err| error!("Error sending GRPC error response: {:?}", err));
            }),
        };
    }
}

impl VehicleDataGrpcServer {
    ///
    /// * `service`: The SDV service to use to dispatch messages to.
    pub fn new(service: HarryVehicleDataPublishers) -> Self {
        Self { service: Arc::new(service) }
    }
    #[instrument(skip_all)]
    async fn send_response(
        sink: UnarySink<PublishVehicleDataResponse>,
        status: PublishVehicleDataResponseStatus,
    ) -> Result<(), Error> {
        let response = PublishVehicleDataResponse { status: status.into(), ..Default::default() };
        sink.success(response)
            .await
            .map_err(move |e| Error::Internal(format!("failed to reply: {:?}", e)))
            .map(|_| ())
    }

    #[instrument(skip_all)]
    fn convert_result_to_status(status: Result<(), String>) -> PublishVehicleDataResponseStatus {
        match status {
            Err(err) => {
                warn!("Internal error: {:?}", err);
                PublishVehicleDataResponseStatus::STATUS_NOT_DELIVERED
            }
            Ok(()) => PublishVehicleDataResponseStatus::STATUS_OK,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_convert_result_to_status() {
        assert_eq!(
            VehicleDataGrpcServer::convert_result_to_status(Ok(())),
            PublishVehicleDataResponseStatus::STATUS_OK
        );
        assert_eq!(
            VehicleDataGrpcServer::convert_result_to_status(Err("error".to_string())),
            PublishVehicleDataResponseStatus::STATUS_NOT_DELIVERED
        );
    }

    #[test]
    fn test_vehicle_speed_request_to_message_usage() {
        use crate::model::vehicle_speed_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishVehicleSpeedRequest;

        let req = PublishVehicleSpeedRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = vehicle_speed_request_to_message(req);
    }

    #[test]
    fn test_telltale_status_request_to_message_usage() {
        use crate::model::telltale_status_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishTelltaleStatusRequest;

        let req = PublishTelltaleStatusRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = telltale_status_request_to_message(req);
    }

    #[test]
    fn test_current_gear_request_to_message_usage() {
        use crate::model::current_gear_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishCurrentGearRequest;

        let req = PublishCurrentGearRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = current_gear_request_to_message(req);
    }

    #[test]
    fn test_tire_pressure_request_to_message_usage() {
        use crate::model::tire_pressure_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishTirePressureRequest;

        let req = PublishTirePressureRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = tire_pressure_request_to_message(req);
    }

    #[test]
    fn test_engine_rpm_request_to_message_usage() {
        use crate::model::engine_rpm_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishEngineRpmRequest;

        let req = PublishEngineRpmRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = engine_rpm_request_to_message(req);
    }

    #[test]
    fn test_range_remaining_request_to_message_usage() {
        use crate::model::range_remaining_request_to_message;
        use harry_vehicle_data_grpc::vehicledata_grpc_service::PublishRangeRemainingRequest;

        let req = PublishRangeRemainingRequest::default();
        // Just verify we can call it. Result correctness is tested in model.rs
        let _ = range_remaining_request_to_message(req);
    }
}
