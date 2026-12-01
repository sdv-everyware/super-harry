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

use crate::state::actions::Blinker;
use crate::state::actions::CustomActions::{self, DeveloperAction};
use crate::state::actions::DeveloperAction::{AddSpeedDelta, ToggleBlinker, ToggleTelltale};
use crate::user_input::UserInputEventHandler;
use har_platform_api::user_input::key_code::KeyCode;
use har_platform_api::user_input::*;
use harry_control_api::vehicle_data::{
    CurrentGear, CurrentGearTopic, Gear, PublishCurrentGear, PublishVehicleDataRequest,
};

/// Keyboard input handler implementation to convert RAW key events to actions.
/// Key assignments:
/// * `up/down`: Increase/decrease speed
/// * `left/right`: Toggle the left/right blinker
/// * `1-9`: Toggle telltales
/// * `PRND`: Switch gear
pub struct KeyboardToVehicleData;

impl Default for KeyboardToVehicleData {
    fn default() -> Self {
        Self::new()
    }
}

impl KeyboardToVehicleData {
    /// Creates a new `KeyboardToVehicleData`.
    pub fn new() -> Self {
        KeyboardToVehicleData
    }
}

impl UserInputEventHandler for KeyboardToVehicleData {
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        if let UserInputEvent::KeyEvent(event) = event {
            log::info!("Processing raw key event: {:?}", event);
            if let KeyAction::Press = event.action {
                match event.code {
                    KeyCode::Up => Some(DeveloperAction(AddSpeedDelta(5f32))),
                    KeyCode::Down => Some(DeveloperAction(AddSpeedDelta(-5f32))),
                    KeyCode::Left => Some(DeveloperAction(ToggleBlinker(Blinker::Left))),
                    KeyCode::Right => Some(DeveloperAction(ToggleBlinker(Blinker::Right))),
                    KeyCode::B => Some(CustomActions::ToggleDebugMode),
                    KeyCode::P => Some(CustomActions::ProcessVehicleDataUpdate(
                        PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                            topic: CurrentGearTopic::Gear,
                            gear: CurrentGear { gear: Gear::P },
                        }),
                    )),
                    KeyCode::R => Some(CustomActions::ProcessVehicleDataUpdate(
                        PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                            topic: CurrentGearTopic::Gear,
                            gear: CurrentGear { gear: Gear::R },
                        }),
                    )),
                    KeyCode::N => Some(CustomActions::ProcessVehicleDataUpdate(
                        PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                            topic: CurrentGearTopic::Gear,
                            gear: CurrentGear { gear: Gear::N },
                        }),
                    )),
                    KeyCode::D => Some(CustomActions::ProcessVehicleDataUpdate(
                        PublishVehicleDataRequest::CurrentGear(PublishCurrentGear {
                            topic: CurrentGearTopic::Gear,
                            gear: CurrentGear { gear: Gear::D },
                        }),
                    )),
                    KeyCode::T => Some(CustomActions::ToggleTheme),
                    KeyCode::M => Some(CustomActions::ToggleVariableMode),
                    KeyCode::S => Some(CustomActions::ToggleVariableSource),
                    KeyCode::L => Some(CustomActions::ToggleLocale),
                    KeyCode::V => Some(CustomActions::ToggleUiVariant),
                    KeyCode::Key1 => Some(DeveloperAction(ToggleTelltale(1))),
                    KeyCode::Key2 => Some(DeveloperAction(ToggleTelltale(2))),
                    KeyCode::Key3 => Some(DeveloperAction(ToggleTelltale(3))),
                    KeyCode::Key4 => Some(DeveloperAction(ToggleTelltale(4))),
                    KeyCode::Key5 => Some(DeveloperAction(ToggleTelltale(5))),
                    KeyCode::Key6 => Some(DeveloperAction(ToggleTelltale(6))),
                    KeyCode::Key7 => Some(DeveloperAction(ToggleTelltale(7))),
                    KeyCode::Key8 => Some(DeveloperAction(ToggleTelltale(8))),
                    KeyCode::Key9 => Some(DeveloperAction(ToggleTelltale(9))),
                    _ => None,
                }
            } else {
                None
            }
        } else {
            None
        }
    }
}
