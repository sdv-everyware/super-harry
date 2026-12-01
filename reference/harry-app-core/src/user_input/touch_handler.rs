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

use crate::state::actions::CustomActions;
use crate::state::actions::{Blinker, DeveloperAction};
use crate::ui::ivi_model::{HvacControl, IviStage};
use crate::ui::model::UiModel;
use crate::user_input::UserInputEventHandler;
use har_platform_api::user_input::tap::{TapAction, TapHandler};
use har_platform_api::user_input::UserInputEvent;
use harry::reducer::Actions;
use std::sync::mpsc::Sender;

/// Hardcoded screen space offset of the speed slider in the Figma design.
/// This is a technical prototype limitation: RawUserInputEvent only contains display-absolute
/// coordinates. We cannot dynamically lookup node geometry/bounds from Rust touch handlers.
/// If the design changes or the UI is rendered on different displays, these coordinates
/// may need manual updates.
const SPEED_SLIDER_LEFT_OFFSET: f32 = 900.0;
const SPEED_SLIDER_TRACK_WIDTH: f32 = 420.0;
const VEHICLE_MAX_SPEED: f32 = 220.0;

/// Touch/click/tap handler for the application.
/// It matches events with node ids and produce the correct action as a response.
#[derive(Default)]
pub struct AppPointerInputHandler {
    tap_handler: TapHandler,
}

impl AppPointerInputHandler {
    /// Creates a new `AppPointerInputHandler`.
    /// Takes a sender to match the framework constructor signature, though it is unused
    /// as actions are now returned directly for state-driven processing.
    pub fn new(_tx: Sender<Actions<CustomActions>>) -> Self {
        Self::default()
    }
}

impl UserInputEventHandler for AppPointerInputHandler {
    /// Processes a user input event and returns a custom action if the event triggered one.
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        if let UserInputEvent::TouchEvent(ref te) = event {
            if te.node_id == "#heartbeat-indicator" {
                use har_platform_api::user_input::RawInputEventType;
                match te.triggering_event.event_type {
                    RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                        return Some(CustomActions::StartHeartbeatLongPress);
                    }
                    RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                        return Some(CustomActions::CancelHeartbeatLongPress);
                    }
                    _ => {}
                }
            }
            if let Some(telltale_name) = IviStage::telltale_name_from_node_id(&te.node_id) {
                use har_platform_api::user_input::RawInputEventType;
                match te.triggering_event.event_type {
                    RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                        return Some(CustomActions::StartTelltaleLongPress(
                            telltale_name.to_string(),
                        ));
                    }
                    RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                        return Some(CustomActions::CancelTelltaleLongPress {
                            node_id: te.node_id.clone(),
                        });
                    }
                    _ => {}
                }
            }
            if te.node_id == "#debug-controls-speed-container" {
                use har_platform_api::user_input::RawInputEventType;
                if matches!(
                    te.triggering_event.event_type,
                    RawInputEventType::TouchStart
                        | RawInputEventType::MouseDown
                        | RawInputEventType::TouchMove
                        | RawInputEventType::MouseMove
                ) {
                    let absolute_x = te.triggering_event.x as f32;
                    let local_x = absolute_x - SPEED_SLIDER_LEFT_OFFSET;
                    let ratio = f32::clamp(local_x / SPEED_SLIDER_TRACK_WIDTH, 0.0, 1.0);
                    let target_speed = ratio * VEHICLE_MAX_SPEED;
                    return Some(CustomActions::ChangeSpeed(target_speed));
                }
            }
        }

        let tap_event = self.tap_handler.process_user_input_event(&event);

        if let Some(tap_event) = tap_event {
            if tap_event.action == TapAction::TapComplete {
                let action = match tap_event.node_id().as_str() {
                    UiModel::NODE_ID_SPEED_GAUGE => Some(CustomActions::ToggleTheme),
                    UiModel::NODE_ID__MODE_VISIBLE => Some(CustomActions::ToggleVariableMode),
                    UiModel::NODE_ID_ERROR_MESSAGE_VISIBLE => Some(CustomActions::DismissError),
                    IviStage::NODE_ID_DEBUG_CLOSE_BTN => Some(CustomActions::ToggleDebugMenu),
                    IviStage::NODE_ID_THEME_LIGHT_BTN => {
                        Some(CustomActions::ChangeThemeMode("Light".to_string()))
                    }
                    IviStage::NODE_ID_IGNORE_VEHICLE_DATA_BTN => {
                        Some(CustomActions::ToggleIgnoreVehicleData)
                    }
                    IviStage::NODE_ID_ALWAYS_HEARTBEAT_BTN => {
                        Some(CustomActions::ToggleAlwaysHeartbeat)
                    }
                    IviStage::NODE_ID_DEBUG_IGNORE_SHOW_SM_OUTLINES_BTN => {
                        Some(CustomActions::ToggleShowSmOutlines)
                    }
                    IviStage::NODE_ID_DEBUG_ENABLE_DEBUG_MODE_BTN => {
                        Some(CustomActions::ToggleDebugMode)
                    }
                    IviStage::NODE_ID_DEBUG_TAB_THEME_BTN => Some(CustomActions::SelectDebugTab(
                        crate::state::app_state::DebugPanelTabSetting::Theme,
                    )),
                    IviStage::NODE_ID_DEBUG_TAB_SM_BTN => Some(CustomActions::SelectDebugTab(
                        crate::state::app_state::DebugPanelTabSetting::SafetyMonitor,
                    )),
                    IviStage::NODE_ID_DEBUG_TELLTALES_TEMP_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleTelltale(10)))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_DOORS_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleTelltale(11)))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_LEFT_BLINKER_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleBlinker(
                            Blinker::Left,
                        )))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_RIGHT_BLINKER_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleBlinker(
                            Blinker::Right,
                        )))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_TRUNK_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleTelltale(14)))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_BATTERY_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleTelltale(15)))
                    }
                    IviStage::NODE_ID_DEBUG_TELLTALES_RANGE_BTN => {
                        Some(CustomActions::DeveloperAction(DeveloperAction::ToggleTelltale(16)))
                    }
                    IviStage::NODE_ID_THEME_DARK_BTN => {
                        Some(CustomActions::ChangeThemeMode("Dark".to_string()))
                    }
                    IviStage::NODE_ID_VAR_COMPACT_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "Compact".to_string(),
                    }),
                    IviStage::NODE_ID_VAR_THIN_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "Thin".to_string(),
                    }),
                    IviStage::NODE_ID_VAR_MODERN_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "Modern".to_string(),
                    }),
                    IviStage::NODE_ID_VAR_RETRO_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "Retro".to_string(),
                    }),
                    IviStage::NODE_ID_VAR_RETROADAS_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "RetroADAS".to_string(),
                    }),
                    IviStage::NODE_ID_VAR_MODERNADAS_BTN => Some(CustomActions::ChangeVariant {
                        node_id: "#HAR-UI".to_string(),
                        variant_spec: "ModernADAS".to_string(),
                    }),
                    IviStage::NODE_ID_PRND_P_BTN => {
                        Some(CustomActions::ChangeGear("P".to_string()))
                    }
                    IviStage::NODE_ID_PRND_R_BTN => {
                        Some(CustomActions::ChangeGear("R".to_string()))
                    }
                    IviStage::NODE_ID_PRND_N_BTN => {
                        Some(CustomActions::ChangeGear("N".to_string()))
                    }
                    IviStage::NODE_ID_PRND_D_BTN => {
                        Some(CustomActions::ChangeGear("D".to_string()))
                    }
                    _ => None,
                };

                if action.is_some() {
                    return action;
                }
            }

            // Delegate to HVAC handler for tap events
            if let Some(action) = HvacControl::process_event(&event, Some(tap_event.action)) {
                return Some(action);
            }
        }

        // Fallback for raw events not handled by TapHandler
        HvacControl::process_event(&event, None)
    }
}

#[cfg(test)]
#[allow(clippy::unwrap_used, clippy::expect_used, clippy::panic)]
mod tests {
    use super::*;
    use har_platform_api::looper::DisplayId;
    use har_platform_api::user_input::{RawInputEventType, RawUserInputEvent, TouchEvent};

    fn create_touch_event(
        node_id: &str,
        event_type: RawInputEventType,
        pointer_id: Option<u64>,
    ) -> UserInputEvent {
        UserInputEvent::TouchEvent(TouchEvent {
            node_id: node_id.to_string(),
            triggering_event: RawUserInputEvent {
                display_id: DisplayId::new(0),
                x: 0.0,
                y: 0.0,
                event_type,
                pointer_id,
            },
        })
    }

    fn create_touch_event_with_coords(
        node_id: &str,
        event_type: RawInputEventType,
        x: f64,
        y: f64,
    ) -> UserInputEvent {
        UserInputEvent::TouchEvent(TouchEvent {
            node_id: node_id.to_string(),
            triggering_event: RawUserInputEvent {
                display_id: DisplayId::new(0),
                x,
                y,
                event_type,
                pointer_id: None,
            },
        })
    }

    #[test]
    fn test_heartbeat_long_press_signals() {
        let mut handler = AppPointerInputHandler::default();

        // TouchStart or MouseDown triggers StartHeartbeatLongPress
        let event = create_touch_event("#heartbeat-indicator", RawInputEventType::TouchStart, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::StartHeartbeatLongPress)));

        let event = create_touch_event("#heartbeat-indicator", RawInputEventType::MouseDown, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::StartHeartbeatLongPress)));

        // TouchEnd or MouseUp triggers CancelHeartbeatLongPress
        let event = create_touch_event("#heartbeat-indicator", RawInputEventType::TouchEnd, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::CancelHeartbeatLongPress)));

        let event = create_touch_event("#heartbeat-indicator", RawInputEventType::MouseUp, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::CancelHeartbeatLongPress)));
    }

    #[test]
    fn test_telltale_long_press_signals() {
        let mut handler = AppPointerInputHandler::default();

        // TouchStart or MouseDown on brake telltale button triggers StartTelltaleLongPress("telltale/brake")
        let event =
            create_touch_event("#debug-controls-telltales-10", RawInputEventType::TouchStart, None);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::StartTelltaleLongPress(ref name)) = action {
            assert_eq!(name, "telltale/brake");
        } else {
            panic!("Expected StartTelltaleLongPress(\"telltale/brake\"), got {:?}", action);
        }

        // TouchEnd or MouseUp on brake telltale button triggers CancelTelltaleLongPress { node_id: "#debug-controls-telltales-10" }
        let event =
            create_touch_event("#debug-controls-telltales-10", RawInputEventType::TouchEnd, None);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::CancelTelltaleLongPress { ref node_id }) = action {
            assert_eq!(node_id, "#debug-controls-telltales-10");
        } else {
            panic!("Expected CancelTelltaleLongPress, got {:?}", action);
        }
    }

    #[test]
    fn test_process_touch_event_toggle_theme() {
        let mut handler = AppPointerInputHandler::default();
        let event = create_touch_event("#driving/speedo-gauge", RawInputEventType::MouseDown, None);
        assert!(handler.process_user_input_event(event).is_none());
        let event = create_touch_event("#driving/speedo-gauge", RawInputEventType::MouseUp, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::ToggleTheme)));
    }

    #[test]
    fn test_process_touch_event_toggle_variable_mode() {
        let mut handler = AppPointerInputHandler::default();
        let event = create_touch_event("#Mode", RawInputEventType::MouseDown, None);
        assert!(handler.process_user_input_event(event).is_none());
        let event = create_touch_event("#Mode", RawInputEventType::MouseUp, None);
        let action = handler.process_user_input_event(event);
        assert!(matches!(action, Some(CustomActions::ToggleVariableMode)));
    }

    #[test]
    fn test_process_touch_event_unmapped_node() {
        let mut handler = AppPointerInputHandler::default();
        let event = create_touch_event("unmapped_node", RawInputEventType::MouseDown, None);
        let action = handler.process_user_input_event(event);
        assert!(action.is_none());
        let event = create_touch_event("unmapped_node", RawInputEventType::MouseUp, None);
        let action = handler.process_user_input_event(event);
        assert!(action.is_none());
    }

    #[test]
    fn test_process_touch_event_wrong_event_type() {
        let mut handler = AppPointerInputHandler::default();
        let event = create_touch_event("#driving/speedo-gauge", RawInputEventType::MouseUp, None);
        let action = handler.process_user_input_event(event);
        assert!(action.is_none());
    }

    #[test]
    fn test_speed_slider_ratio_and_clamps() {
        let mut handler = AppPointerInputHandler::default();
        let node = "#debug-controls-speed-container";

        // Speed slider left offset is 900.0, width is 420.0, max speed is 220.0
        // Leftmost bound (x = 900.0) -> ratio 0.0 -> speed 0.0
        let event = create_touch_event_with_coords(node, RawInputEventType::TouchStart, 900.0, 0.0);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::ChangeSpeed(speed)) = action {
            assert_eq!(speed, 0.0);
        } else {
            panic!("Expected ChangeSpeed, got {:?}", action);
        }

        // Midpoint (x = 1110.0) -> ratio 0.5 -> speed 110.0
        let event = create_touch_event_with_coords(node, RawInputEventType::TouchMove, 1110.0, 0.0);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::ChangeSpeed(speed)) = action {
            assert_eq!(speed, 110.0);
        } else {
            panic!("Expected ChangeSpeed, got {:?}", action);
        }

        // Rightmost bound (x = 1320.0) -> ratio 1.0 -> speed 220.0
        let event = create_touch_event_with_coords(node, RawInputEventType::MouseMove, 1320.0, 0.0);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::ChangeSpeed(speed)) = action {
            assert_eq!(speed, 220.0);
        } else {
            panic!("Expected ChangeSpeed, got {:?}", action);
        }

        // Left out of bounds (x = 800.0) -> clamped to 0.0 -> speed 0.0
        let event = create_touch_event_with_coords(node, RawInputEventType::TouchMove, 800.0, 0.0);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::ChangeSpeed(speed)) = action {
            assert_eq!(speed, 0.0);
        } else {
            panic!("Expected ChangeSpeed, got {:?}", action);
        }

        // Right out of bounds (x = 1500.0) -> clamped to 1.0 -> speed 220.0
        let event = create_touch_event_with_coords(node, RawInputEventType::TouchMove, 1500.0, 0.0);
        let action = handler.process_user_input_event(event);
        if let Some(CustomActions::ChangeSpeed(speed)) = action {
            assert_eq!(speed, 220.0);
        } else {
            panic!("Expected ChangeSpeed, got {:?}", action);
        }
    }
}
