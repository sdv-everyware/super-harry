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

use adas_renderer::{model::Uniform, MaterialCustomization, MaterialName, NodeCustomization};
use oem_signals_reference::models::adas::CarVizBodyPaint;
use oem_signals_reference::models::core::{BodyState, LightState, SeatbeltState};

/// EgoCustomizations is used to change the appearance of the ego car in the visualization.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct EgoCustomizations {
    pub(crate) wheel_steering_angle: f32,
    pub(crate) body_paint: Option<CarVizBodyPaint>,
    pub(crate) seatbelt_state: (bool, SeatbeltState),
    pub(crate) light_state: LightState,
    pub(crate) body_state: BodyState,
    pub(crate) material_customizations: Vec<MaterialCustomization<'static>>,
    pub(crate) node_customizations: Vec<NodeCustomization<'static>>,
    pub(crate) door_opening: [f32; 6], // [driver, passenger, rl, rr, front_trunk, rear_trunk]
}

impl EgoCustomizations {
    /// Constructs a new, default `EgoCustomizations`.
    pub fn new() -> EgoCustomizations {
        Self::default()
    }

    /// Checks if a door is open based on its animation factor.
    pub fn is_door_open(&self, index: usize) -> bool {
        self.door_opening[index] > 0.001
    }

    /// Returns the wheel steering angle in degrees.
    pub fn get_wheel_steering_angle(&self) -> f32 {
        self.wheel_steering_angle
    }

    /// Returns the custom body paint configuration if set.
    pub fn get_body_paint(&self) -> Option<CarVizBodyPaint> {
        self.body_paint
    }

    /// Returns the seatbelt warning state and status.
    pub fn get_seatbelt_state(&self) -> (bool, SeatbeltState) {
        self.seatbelt_state
    }

    /// Returns the vehicle exterior lights state.
    pub fn get_light_state(&self) -> LightState {
        self.light_state
    }

    /// Returns the vehicle body state (doors, trunk).
    pub fn get_body_state(&self) -> BodyState {
        self.body_state
    }

    /// Returns the continuous door opening factors array:
    /// [driver, passenger, rl, rr, front_trunk, rear_trunk].
    pub fn get_door_opening(&self) -> [f32; 6] {
        self.door_opening
    }

    /// Sets the steering angle of the ego vehicle's wheels.
    pub fn steering_angle(self, steering_angle: f32) -> Self {
        EgoCustomizations { wheel_steering_angle: steering_angle, ..self }
    }

    /// Applies a custom body paint color and material properties to the ego vehicle.
    pub fn body_paint(self, body_paint: Option<CarVizBodyPaint>) -> Self {
        EgoCustomizations { body_paint, ..self }
    }

    /// Updates the visualization based on seatbelt status, potentially highlighting
    /// unfastened seats.
    pub fn seatbelt_state(self, show_seatbelt_state: bool, seatbelt_state: SeatbeltState) -> Self {
        EgoCustomizations { seatbelt_state: (show_seatbelt_state, seatbelt_state), ..self }
    }

    /// Sets the state of the vehicle's exterior lights (headlights, turn signals, etc.).
    pub fn light_state(self, light_state: LightState) -> Self {
        EgoCustomizations { light_state, ..self }
    }

    /// Sets the physical state of the vehicle body, such as open doors or trunks.
    pub fn body_state(self, body_state: BodyState) -> Self {
        EgoCustomizations { body_state, ..self }
    }

    /// Sets the opening factor for doors and trunks (0.0 = closed, 1.0 = open).
    pub fn door_opening(self, door_opening: [f32; 6]) -> Self {
        EgoCustomizations { door_opening, ..self }
    }

    /// Applies arbitrary raw material and node customizations to the ego vehicle model.
    pub fn customizations(
        self,
        material_customizations: Vec<MaterialCustomization<'static>>,
        node_customizations: Vec<NodeCustomization<'static>>,
    ) -> Self {
        EgoCustomizations { material_customizations, node_customizations, ..self }
    }

    // In this function we construct the jumbo list of customizations that gets passed
    // to the renderer when creating the RenderCommand for the ego car. This is where
    // all of the magic node and material
    // names are defined.
    pub(crate) fn compute(
        &self,
        wheel_rotation: f32,
        _time_elapsed: f32,
    ) -> (
        smallvec::SmallVec<[MaterialCustomization<'static>; 8]>,
        smallvec::SmallVec<[NodeCustomization<'static>; 32]>,
    ) {
        // Compute the wheel transforms, and supply those as custom node transforms.
        let tire_rotation = glam::Mat4::from_rotation_x(wheel_rotation.to_radians());
        let tire_turn = glam::Mat4::from_rotation_y((-self.wheel_steering_angle).to_radians());
        // Front driver tire
        let tire1_transform =
            NodeCustomization::transform("tire_front_left", tire_turn * tire_rotation);
        // Front passenger tire
        let tire2_transform =
            NodeCustomization::transform("tire_front_right", tire_turn * tire_rotation);
        // Rear driver tire
        let tire3_transform = NodeCustomization::transform("tire_rear_left", tire_rotation);
        // Rear passenger tire
        let tire4_transform = NodeCustomization::transform("tire_rear_right", tire_rotation);

        let mut node_customizations = smallvec::smallvec![
            tire1_transform,
            tire2_transform,
            tire3_transform,
            tire4_transform,
        ];
        let mut paint_customizations = smallvec::SmallVec::new();

        // Apply the body paint customization if we have one.
        if let Some(body_paint) = self.body_paint {
            paint_customizations.push(MaterialCustomization {
                name: MaterialName::Specific("body_paint"),
                uniforms: smallvec::smallvec![
                    Uniform::BaseColorFactor([
                        body_paint.color.0 as f32 / 255.0,
                        body_paint.color.1 as f32 / 255.0,
                        body_paint.color.2 as f32 / 255.0,
                        1.0,
                    ]),
                    Uniform::MetallicFactor(body_paint.metallic),
                    Uniform::RoughnessFactor(body_paint.roughness),
                ],
            });
        }

        // Apply the seatbelt state customization (to hide the roof and highlight seats red)
        if self.seatbelt_state.0
            && (!self.seatbelt_state.1.driver_seatbelt_fastened
                || !self.seatbelt_state.1.passenger_seatbelt_fastened)
        {
            // Hide the roof; should upgrade this to an opacity animation.
            node_customizations.push(NodeCustomization::visible("roof", false));
            // GM Bolt specific: also hide rear_trunk to see inside better
            node_customizations.push(NodeCustomization::visible("rear_trunk", false));

            // We customize the "seat_driver" material for a driver seatbelt reminder
            if !self.seatbelt_state.1.driver_seatbelt_fastened {
                paint_customizations.push(MaterialCustomization {
                    name: MaterialName::Specific("seat_driver"),
                    uniforms: smallvec::smallvec![Uniform::BaseColorFactor([1.0, 0.0, 0.0, 1.0])],
                });
                // GM Bolt alias
                paint_customizations.push(MaterialCustomization {
                    name: MaterialName::Specific("interior_fourth"),
                    uniforms: smallvec::smallvec![Uniform::BaseColorFactor([1.0, 0.0, 0.0, 1.0])],
                });
            }

            // ...and the same for a passenger seatbelt reminder
            if !self.seatbelt_state.1.passenger_seatbelt_fastened {
                paint_customizations.push(MaterialCustomization {
                    name: MaterialName::Specific("seat_passenger"),
                    uniforms: smallvec::smallvec![Uniform::BaseColorFactor([1.0, 0.0, 0.0, 1.0])],
                });
                // GM Bolt alias
                paint_customizations.push(MaterialCustomization {
                    name: MaterialName::Specific("interior_seats_prt_3"),
                    uniforms: smallvec::smallvec![Uniform::BaseColorFactor([1.0, 0.0, 0.0, 1.0])],
                });
            }
        }

        // Apply the door states
        if self.is_door_open(0) {
            node_customizations.push(NodeCustomization::transform(
                "door_front_left",
                glam::Mat4::from_rotation_z((45.0 * self.door_opening[0]).to_radians()),
            ));
        }
        if self.is_door_open(2) {
            node_customizations.push(NodeCustomization::transform(
                "door_rear_left",
                glam::Mat4::from_rotation_z((45.0 * self.door_opening[2]).to_radians()),
            ));
        }
        if self.is_door_open(1) {
            node_customizations.push(NodeCustomization::transform(
                "door_front_right",
                glam::Mat4::from_rotation_z((45.0 * self.door_opening[1]).to_radians()),
            ));
        }
        if self.is_door_open(3) {
            node_customizations.push(NodeCustomization::transform(
                "door_rear_right",
                glam::Mat4::from_rotation_z((45.0 * self.door_opening[3]).to_radians()),
            ));
        }
        if self.is_door_open(5) {
            node_customizations.push(NodeCustomization::transform(
                "rear_trunk",
                glam::Mat4::from_rotation_x((60.0 * self.door_opening[5]).to_radians()),
            ));
        }
        if self.is_door_open(4) {
            node_customizations.push(NodeCustomization::transform(
                "front_trunk",
                glam::Mat4::from_rotation_x((-60.0 * self.door_opening[4]).to_radians()),
            ));
        }

        // See rcomp#359 for ticket on implementing cycling of turn signals in the visualization.
        // We did it previously, but not in a way that also works for vehicles which have cyclic
        // turn signals (the blinking is built in to the
        // signal on CAN).

        // Apply the lights. If a light is ON then we show the "${light}_on" node and hide
        // the "${light}_off" node,
        // otherwise we do the opposite.
        node_customizations.push(NodeCustomization::visible(
            "left_indicator_off",
            !self.light_state.turn_left.on(),
        ));
        node_customizations
            .push(NodeCustomization::visible("left_indicator_on", self.light_state.turn_left.on()));
        node_customizations.push(NodeCustomization::visible(
            "right_indicator_off",
            !self.light_state.turn_right.on(),
        ));
        node_customizations.push(NodeCustomization::visible(
            "right_indicator_on",
            self.light_state.turn_right.on(),
        ));
        node_customizations
            .push(NodeCustomization::visible("main_beam_off", !self.light_state.main_beam.on()));
        node_customizations
            .push(NodeCustomization::visible("main_beam_on", self.light_state.main_beam.on()));
        node_customizations
            .push(NodeCustomization::visible("high_beam_off", !self.light_state.high_beam.on()));
        node_customizations
            .push(NodeCustomization::visible("high_beam_on", self.light_state.high_beam.on()));
        node_customizations.push(NodeCustomization::visible(
            "daytime_running_lamp_off",
            !self.light_state.daytime_running_lamp.on(),
        ));
        node_customizations.push(NodeCustomization::visible(
            "daytime_running_lamp_on",
            self.light_state.daytime_running_lamp.on(),
        ));
        node_customizations
            .push(NodeCustomization::visible("brake_lamp_off", !self.light_state.brakes.on()));
        node_customizations
            .push(NodeCustomization::visible("brake_lamp_on", self.light_state.brakes.on()));
        node_customizations.push(NodeCustomization::visible(
            "reverse_lamp_off",
            !self.light_state.reverse_light.on(),
        ));
        node_customizations.push(NodeCustomization::visible(
            "reverse_lamp_on",
            self.light_state.reverse_light.on(),
        ));

        node_customizations.extend(self.node_customizations.clone());
        paint_customizations.extend(self.material_customizations.clone());

        (paint_customizations, node_customizations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_ego_customizations_derive() {
        let e1 = EgoCustomizations::new()
            .light_state(oem_signals_reference::models::core::LightState::default())
            .body_state(oem_signals_reference::models::core::BodyState::default())
            .customizations(vec![], vec![]);
        let e2 = e1.clone();
        assert!(e1 == e2);
        let _s = format!("{:?}", e1);
    }
}
