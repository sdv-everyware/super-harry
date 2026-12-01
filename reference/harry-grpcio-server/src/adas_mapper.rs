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

use harry_control_api::vehicle_data as api;
use harry_vehicle_data_grpc::vehicledata as grpc;

pub fn map_object_state(state: grpc::AdasObjectState) -> api::AdasObjectState {
    match state {
        grpc::AdasObjectState::ADAS_OBJECT_STATE_NORMAL => api::AdasObjectState::Normal,
        grpc::AdasObjectState::ADAS_OBJECT_STATE_LEAD => api::AdasObjectState::Lead,
        grpc::AdasObjectState::ADAS_OBJECT_STATE_WARNING => api::AdasObjectState::Warning,
        grpc::AdasObjectState::ADAS_OBJECT_STATE_IN_BLINDSPOT_LEFT => {
            api::AdasObjectState::InBlindspotLeft
        }
        grpc::AdasObjectState::ADAS_OBJECT_STATE_IN_BLINDSPOT_RIGHT => {
            api::AdasObjectState::InBlindspotRight
        }
    }
}

pub fn map_spline_state(state: grpc::AdasSplineState) -> api::AdasSplineState {
    match state {
        grpc::AdasSplineState::ADAS_SPLINE_STATE_NORMAL => api::AdasSplineState::Normal,
        grpc::AdasSplineState::ADAS_SPLINE_STATE_ACTIVE => api::AdasSplineState::Active,
        grpc::AdasSplineState::ADAS_SPLINE_STATE_WARNING => api::AdasSplineState::Warning,
    }
}

pub fn map_line_type(line_type: grpc::AdasLineType, dash_length: u32) -> api::AdasLineType {
    match line_type {
        grpc::AdasLineType::ADAS_LINE_TYPE_SOLID => api::AdasLineType::Solid,
        grpc::AdasLineType::ADAS_LINE_TYPE_DASHED => api::AdasLineType::Dashed(dash_length),
        grpc::AdasLineType::ADAS_LINE_TYPE_DOUBLE_SOLID => api::AdasLineType::DoubleSolid,
        grpc::AdasLineType::ADAS_LINE_TYPE_BOTTS_DOTS => api::AdasLineType::BottsDots,
    }
}

pub fn map_lateral_control_state(state: grpc::LateralControlState) -> api::LateralControlState {
    match state {
        grpc::LateralControlState::LATERAL_CONTROL_STATE_UNAVAILABLE => {
            api::LateralControlState::Unavailable
        }
        grpc::LateralControlState::LATERAL_CONTROL_STATE_AVAILABLE => {
            api::LateralControlState::Available
        }
        grpc::LateralControlState::LATERAL_CONTROL_STATE_ENGAGED => {
            api::LateralControlState::Engaged
        }
    }
}
