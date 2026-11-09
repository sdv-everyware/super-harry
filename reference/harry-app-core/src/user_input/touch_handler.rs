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
use crate::user_input::UserInputEventHandler;
use har_platform_api::user_input::tap::{TapAction, TapHandler};
use har_platform_api::user_input::UserInputEvent;

/// Touch/click/tap handler for the application.
/// It matches events with node ids and produce the correct action as a response.
#[derive(Default)]
pub struct AppPointerInputHandler {
    tap_handler: TapHandler,
}

impl UserInputEventHandler for AppPointerInputHandler {
    /// Processes a user input event and returns a custom action if the event triggered one.
    fn process_user_input_event(&mut self, event: UserInputEvent) -> Option<CustomActions> {
        if let Some(tap_event) = self.tap_handler.process_user_input_event(&event) {
            match tap_event.action {
                TapAction::TapComplete => match tap_event.node_id().as_str() {
                    "#driving/speedo-gauge" => Some(CustomActions::ToggleTheme),
                    "#Mode" => Some(CustomActions::ToggleVariableMode),
                    other_node_id => {
                        log::info!("Unexpected node clicked: {other_node_id:?}");
                        None
                    }
                },
                TapAction::TapCanceled => {
                    log::debug!("Tap event canceled: {:?}", tap_event);
                    None
                }
            }
        } else {
            None
        }
    }
}

#[cfg(test)]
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
}
