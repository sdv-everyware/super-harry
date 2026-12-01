// Copyright (C) 2026 The Android Open Source Project
//
// Licensed under the Apache License, Version 2.0 (the "License");
// you may not use this file except in compliance with the License.
// You may obtain a copy of the License at
//
//      http://www.apache.org/licenses/LICENSE-2.0
//
// Unless required by applicable law or agreed to in writing, software
// distributed under the License is distributed on an "AS IS" BASIS,
// WITHOUT WARRANTIES OR CONDITIONS OF ANY KIND, either express or implied.
// See the License for the specific language governing permissions and
// limitations under the License.

use adas_renderer::{model::Uniform, MaterialCustomization, MaterialName, RenderModel, Renderer};
use oem_signals_reference::models::adas::{CarVizObjectTrackingState, CarVizObjectType};
use oem_signals_reference::models::core::Blindspots;
use oem_signals_reference::FilteredVehicleSignals;
use std::time::Duration;
use viz_framework::{Color, Spring};

use super::{
    ego_customizations::EgoCustomizations, lane_highlight::LaneHighlightMaterial,
    lane_line::LaneLineMaterial, lateral_control_indicator, parking_spline::ParkingSpline,
};

/// This information is commonly used by lane and line shaders to populate uniforms.
struct AdasLaneState {
    pub lane_view_range: f32,
    pub front_fade_start: f32,
    pub front_fade_end: f32,
    pub rear_fade_start: f32,
    pub rear_fade_end: f32,
    pub lane_keep_available_amount: f32,
    pub lane_keep_active_amount: f32,
}

/// Persistent assets initialized once per renderer instance, such as 3D models and geometry.
pub struct VisualizationAssets {
    /// Loaded `RenderModel` instances corresponding to standard viz objects
    /// (e.g. vehicles, pedestrians).
    pub models: Vec<RenderModel>,
    /// The computed parking spline path used for drawing the vehicle's predicted trajectory.
    pub parking_spline: ParkingSpline,
}

/// The state configuration for the ADAS visualization at a specific point in time.
#[derive(PartialEq)]
pub struct VisualizationState {
    /// The color used to clear the frame before rendering.
    pub background_color: Color,
    /// Settings for customizing the appearance of the ego vehicle.
    pub ego_customizations: EgoCustomizations,
    /// Simulated rotation angle for the ego vehicle's wheels, calculated over time based on speed.
    pub wheel_rotation_angle: f32,
    /// Cumulative elapsed time used for animations (e.g. wheel rotation, blindspot sweeps).
    pub time_elapsed: f32,
    /// Information matching the ego object type to a specific 3D model and dimensional bounds.
    pub ego_model_info: CarVizObjectType,
    /// Settings governing if and how the lateral control indicators (steering path)
    /// should be displayed.
    pub lateral_control_indicator_settings:
        lateral_control_indicator::LateralControlIndicatorSettings,
    /// Springs controlling the animation of the 6 doors (fl, fr, rl, rr, hood, trunk).
    pub door_springs: [Spring; 6],
}

impl VisualizationAssets {
    /// Constructs a new `VisualizationAssets` context.
    ///
    /// Requires the `renderer` to construct backend-specific geometry elements
    /// like the parking spline, based on the provided ego `models`.
    pub fn new(renderer: &mut Renderer, models: Vec<RenderModel>) -> std::io::Result<Self> {
        let parking_spline = ParkingSpline::new(renderer, &models[0]);
        Ok(Self { models, parking_spline })
    }
}

impl VisualizationState {
    /// Initializes a new visualization state defaults based on the provided ego model.
    pub fn new(ego_model_info: CarVizObjectType) -> Self {
        Self {
            background_color: Color::from_u8s(0, 0, 0, 255),
            ego_customizations: EgoCustomizations::new(),
            wheel_rotation_angle: 0.0,
            time_elapsed: 0.0,
            ego_model_info,
            lateral_control_indicator_settings:
                lateral_control_indicator::LateralControlIndicatorSettings::default(),
            door_springs: [Spring::new(0.0, 400.0, 40.0); 6],
        }
    }
}

/// Helper function to update dynamically changing asset structures, such as evaluating
/// new points for the parking spline based on sensor data.
pub fn update_assets(
    assets: &mut VisualizationAssets,
    renderer: &mut Renderer,
    front_parking_sensors: &[f32],
    rear_parking_sensors: &[f32],
    dt: f32,
) {
    assets.parking_spline.evaluate(renderer, front_parking_sensors, rear_parking_sensors, dt);
}

/// The core visualization command generator. Translates raw `FilteredVehicleSignals`
/// and visual state into low-level rendering commands dispatched to the `Frame`.
#[allow(clippy::too_many_arguments)]
pub fn visualization_function<'a>(
    frame: &mut viz_framework::Frame<'_, 'a>,
    signals: &FilteredVehicleSignals,
    assets: &'a VisualizationAssets,
    blindspots: &Blindspots,
    time: Duration,
    state: &mut VisualizationState,
    lane_keep_available: f32,
    lane_keep_active: f32,
) {
    // 1. Update state logic (wheels, time)
    const SCALE_FACTOR: f32 = 5.0;
    const MAX_VELOCITY: f32 = 15.0;
    let dt = time.as_secs_f32() - state.time_elapsed;
    state.time_elapsed = time.as_secs_f32();
    state.wheel_rotation_angle = (state.wheel_rotation_angle
        + (signals.speed.min(MAX_VELOCITY) * dt * 180.0 / SCALE_FACTOR))
        % 360.0;

    // Update door springs
    let signals_doors = [
        signals.body_state.door_state_driver,
        signals.body_state.door_state_passenger,
        signals.body_state.door_state_rl,
        signals.body_state.door_state_rr,
        signals.body_state.door_state_front_trunk,
        signals.body_state.door_state_rear_trunk,
    ];

    let animation_duration = Duration::from_secs_f32(dt);
    for i in 0..6 {
        state.door_springs[i].set_target(if signals_doors[i].is_open() { 1.0 } else { 0.0 });
        state.door_springs[i].update(animation_duration);
    }

    // 2. Generate commands
    frame.clear(state.background_color);

    if lane_keep_available > 0.01 {
        let front_fade_end = if !signals.lanes.lanes.is_empty() {
            signals.lanes.lanes[0].end()
        } else {
            signals.lanes.front_lane_view_range
        };

        let lane_state = AdasLaneState {
            lane_view_range: signals.lanes.front_lane_view_range,
            front_fade_start: 0.0,
            front_fade_end,
            rear_fade_start: signals.lanes.rear_lane_view_range,
            rear_fade_end: (signals.lanes.rear_lane_view_range + 3.0),
            lane_keep_available_amount: lane_keep_available,
            lane_keep_active_amount: lane_keep_active,
        };

        let lane_mat = LaneHighlightMaterial {
            alpha_factor: lane_state.lane_view_range,
            fade_start: lane_state.front_fade_start,
            fade_end: lane_state.front_fade_end,
            rear_fade_start: lane_state.rear_fade_start,
            rear_fade_end: lane_state.rear_fade_end,
            opacity: lane_state.lane_keep_available_amount,
            saturation_factor: lane_state.lane_keep_active_amount,
        };

        super::lane_highlight::draw_lanes(frame, &signals.lanes.lanes, lane_mat.clone(), None);
        super::lane_highlight::draw_lanes(
            frame,
            &signals.lanes.lane_decorations,
            lane_mat,
            Some(0),
        );

        let line_mat = LaneLineMaterial {
            alpha_cutoff: lane_state.lane_view_range,
            saturation_factor: 1.0,
            opacity: lane_state.lane_keep_available_amount,
            rear_fade_start: lane_state.rear_fade_start,
            rear_fade_end: lane_state.rear_fade_end,
        };
        super::lane_line::draw_lane_lines(
            frame,
            &signals.lanes.lines,
            signals.lanes.line_offset,
            line_mat,
        );

        super::lateral_control_indicator::draw_lateral_control_indicators(
            frame,
            &state.lateral_control_indicator_settings,
        );
    }

    // Let the blindspots be drawn via Frame API
    super::blindspot::draw_blindspots(frame, blindspots, &signals.lanes, state.time_elapsed);

    for object in &signals.objects {
        let desired_width = object.object_type.width;
        let model_index = object.object_type.index;
        let model = &assets.models[model_index];
        let bounds = model.bounding_box();
        let model_width = bounds.max[0] - bounds.min[0];
        let center_x = -(bounds.max[0] + bounds.min[0]) / 2.0;
        let scale = desired_width / model_width;
        let transform = glam::Mat4::from_translation(glam::Vec3::new(
            object.lateral_offset,
            object.ground_offset,
            object.longitudinal_offset,
        )) * glam::Mat4::from_scale(glam::Vec3::splat(scale))
            * glam::Mat4::from_translation(glam::Vec3::new(
                center_x,
                -bounds.min[1],
                -bounds.min[2],
            ))
            * glam::Mat4::from_rotation_y(object.heading.to_radians());

        let color_customization = |r, g, b, a| {
            (
                Some(vec![MaterialCustomization {
                    name: MaterialName::Any,
                    uniforms: smallvec::smallvec![Uniform::BaseColorFactor([r, g, b, 1.0])],
                }]),
                None,
                a,
            )
        };

        let (material_customizations, node_customizations, opacity) = match &object.tracking_state {
            CarVizObjectTrackingState::Lead => color_customization(0.1, 0.2, 0.9, 1.0),
            CarVizObjectTrackingState::Tracked => color_customization(0.7, 0.7, 0.7, 1.0),
            CarVizObjectTrackingState::Visible => color_customization(0.7, 0.7, 0.7, 0.6),
            CarVizObjectTrackingState::Warn | CarVizObjectTrackingState::WarnWithAlphaMask(..) => {
                color_customization(1.0, 0.0, 0.0, 1.0)
            }
            CarVizObjectTrackingState::Custom(r, g, b, a) => color_customization(*r, *g, *b, *a),
            CarVizObjectTrackingState::MaterialTransform {
                material,
                node_customizations,
                opacity,
            } => (Some(material.clone()), Some(node_customizations.clone()), *opacity),
            CarVizObjectTrackingState::Ignore => {
                (object.object_type.material_customizations.clone(), None, 1.0)
            }
        };

        frame.draw_model(
            model,
            transform,
            opacity,
            node_customizations.map(smallvec::SmallVec::from_vec),
            material_customizations.map(smallvec::SmallVec::from_vec),
        );
    }

    let ego_model = &assets.models[state.ego_model_info.index];
    let desired_width = state.ego_model_info.width;
    let ego_bounds = ego_model.bounding_box();
    let model_width = ego_bounds.max[0] - ego_bounds.min[0];
    let ego_scale = desired_width / model_width;
    let ego_center_x = -(ego_bounds.max[0] + ego_bounds.min[0]) / 2.0;
    state.ego_customizations.door_opening = [
        state.door_springs[0].value,
        state.door_springs[1].value,
        state.door_springs[2].value,
        state.door_springs[3].value,
        state.door_springs[4].value,
        state.door_springs[5].value,
    ];

    let (paint_customizations, node_customizations) =
        state.ego_customizations.compute(state.wheel_rotation_angle, state.time_elapsed);
    let ego_car_material =
        if !paint_customizations.is_empty() { Some(paint_customizations) } else { None };

    let transform = glam::Mat4::from_scale(glam::Vec3::splat(ego_scale))
        * glam::Mat4::from_translation(glam::Vec3::new(
            ego_center_x,
            -ego_bounds.min[1],
            ego_bounds.max[2],
        ))
        * glam::Mat4::from_rotation_y(
            (-state.ego_customizations.wheel_steering_angle * 0.15).to_radians(),
        );

    let mut mapped_nodes = smallvec::SmallVec::new();
    for n in node_customizations {
        mapped_nodes.push(adas_renderer::NodeCustomization {
            name: n.name,
            transform: n.transform,
            visible: n.visible,
            opacity: n.opacity,
        });
    }

    frame.draw_model(ego_model, transform, 1.0, Some(mapped_nodes), ego_car_material);

    frame.draw_geometry(&assets.parking_spline.geometry, transform, None, None);
}
