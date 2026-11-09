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

use crate::user_input::{RawInputEventType, RawUserInputEvent, TouchEvent, UserInputEvent};
use std::collections::HashMap;

/// Represents a tap event.
#[derive(Debug, Clone, PartialEq)]
pub struct TapEvent {
    /// The touch event that triggered this tap event.
    pub touch_event: TouchEvent,
    /// The action of the tap event.
    pub action: TapAction,
}

impl TapEvent {
    /// Returns the node id of the touch event.
    pub fn node_id(&self) -> &String {
        &self.touch_event.node_id
    }
}

/// Represents the action of a tap event.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum TapAction {
    /// A tap was completed, meaning a touch down and up occurred on the same node.
    TapComplete,
    /// A tap was canceled. This happens when a touch gesture starts on one node but ends on
    /// another. The `TapEvent` is sent to the node where the gesture started.
    TapCanceled,
}

/// A handler for processing touch events and detecting taps.
#[derive(Default, Debug)]
pub struct TapHandler {
    // Key: pointer_id, Value: TouchEvent
    start_touches: HashMap<u64, TouchEvent>,
}

impl TapHandler {
    /// Processes a `UserInputEvent` and returns an optional `TapEvent`.
    ///
    /// This method is the main entry point for the `TapHandler`. It tracks the state of touch
    /// events to detect taps.
    ///
    /// - `UserInputEvent::TouchEvent`: These are processed to detect `TapComplete` or `TapCanceled`
    ///   events. A `TouchStart` or `MouseDown` event marks the beginning of a potential tap, and a
    ///   `TouchEnd` or `MouseUp` completes it.
    ///
    /// - `UserInputEvent::RawUserInputEvent`: A `TouchEnd` or `MouseUp` event will clear the
    ///   internal state for the corresponding pointer. This is important for cases where a touch
    ///   is released outside of any interactive node.
    ///
    /// - `UserInputEvent::KeyEvent`, etc.: These are ignored.
    pub fn process_user_input_event(&mut self, input_event: &UserInputEvent) -> Option<TapEvent> {
        match input_event {
            UserInputEvent::KeyEvent(_) | UserInputEvent::ToggleDebugMode => None,
            UserInputEvent::TouchEvent(touch_event) => self.process_touch_event(touch_event),
            // Reset touch states for pointer ids that was released.
            UserInputEvent::RawUserInputEvent(RawUserInputEvent {
                event_type: RawInputEventType::MouseUp | RawInputEventType::TouchEnd,
                pointer_id,
                ..
            }) => {
                self.start_touches.remove(&pointer_id.unwrap_or(0));
                None
            }
            UserInputEvent::RawUserInputEvent(_) => None,
        }
    }

    /// Processes a `TouchEvent` and returns an optional `TapEvent`.
    ///
    /// A `TapComplete` event is generated when a `TouchEnd` event occurs on the same node
    /// as the corresponding `TouchStart` event for the same pointer.
    ///
    /// A `TapCanceled` event is generated when the `TouchEnd` event occurs on a different
    /// node. The cancellation event is sent to the node that received the `TouchStart`.
    fn process_touch_event(&mut self, touch_event: &TouchEvent) -> Option<TapEvent> {
        let pointer_id = touch_event.triggering_event.pointer_id.unwrap_or(0);
        log::info!("Tap state before handling {touch_event:?}\nState: {:?}", self.start_touches);

        match touch_event.triggering_event.event_type {
            RawInputEventType::TouchStart | RawInputEventType::MouseDown => {
                self.start_touches.insert(pointer_id, touch_event.clone());
                None
            }
            RawInputEventType::TouchEnd | RawInputEventType::MouseUp => {
                if let Some(start_touch) = self.start_touches.remove(&pointer_id) {
                    return if start_touch.node_id == touch_event.node_id {
                        Some(TapEvent {
                            touch_event: touch_event.clone(),
                            action: TapAction::TapComplete,
                        })
                    } else {
                        // We send the cancellation signal on the node where the touch started.
                        let mut tap_cancel_event = touch_event.clone();
                        // Reset the touch when it was released on another node.
                        let _ = self.start_touches.remove(&pointer_id);
                        tap_cancel_event.node_id = start_touch.node_id;
                        Some(TapEvent {
                            touch_event: tap_cancel_event,
                            action: TapAction::TapCanceled,
                        })
                    };
                }
                None
            }
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::looper::DisplayId;
    use crate::user_input::{RawInputEventType, RawUserInputEvent, TouchEvent, UserInputEvent};

    fn create_user_input_touch_event(
        node_id: &str,
        pointer_id: u64,
        event_type: RawInputEventType,
    ) -> UserInputEvent {
        UserInputEvent::TouchEvent(TouchEvent {
            triggering_event: create_raw_user_input(pointer_id, event_type),
            node_id: node_id.to_string(),
        })
    }

    fn create_raw_user_input(pointer_id: u64, event_type: RawInputEventType) -> RawUserInputEvent {
        RawUserInputEvent {
            display_id: DisplayId::new(0),
            x: 0.0,
            y: 0.0,
            event_type,
            pointer_id: Some(pointer_id),
        }
    }

    fn get_touch_event(user_input: UserInputEvent) -> TouchEvent {
        if let UserInputEvent::TouchEvent(touch_event) = user_input {
            touch_event
        } else {
            panic!("Expected TouchEvent");
        }
    }

    #[test]
    fn test_tap_handler_simple_tap() {
        let mut handler = TapHandler::default();
        let down_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let up_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_event), None);
        let tap_event = handler.process_user_input_event(&up_event);
        assert_eq!(
            tap_event,
            Some(TapEvent {
                touch_event: get_touch_event(up_event),
                action: TapAction::TapComplete
            })
        );
    }

    #[test]
    fn test_tap_handler_node_mismatch_is_tap_canceled() {
        let mut handler = TapHandler::default();
        let down_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let up_event = create_user_input_touch_event("node2", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_event), None);

        let tap_event = handler.process_user_input_event(&up_event);

        // The TapCanceled event should be sent to the starting node.
        let mut expected_touch_event = get_touch_event(up_event);
        expected_touch_event.node_id = "node1".to_string();

        assert_eq!(
            tap_event,
            Some(TapEvent { touch_event: expected_touch_event, action: TapAction::TapCanceled })
        );
    }

    #[test]
    fn test_tap_handler_no_tap_if_finger_mismatch() {
        let mut handler = TapHandler::default();
        let down_event_1 = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let down_event_2 = create_user_input_touch_event("node1", 2, RawInputEventType::TouchStart);
        let up_event_1 = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_event_1), None);
        assert_eq!(handler.process_user_input_event(&down_event_2), None);
        let tap_event = handler.process_user_input_event(&up_event_1);
        assert_eq!(
            tap_event,
            Some(TapEvent {
                touch_event: get_touch_event(up_event_1),
                action: TapAction::TapComplete
            })
        );
        // Check that the second touch is still active
        assert!(handler.start_touches.contains_key(&2));
    }

    #[test]
    fn test_tap_handler_ignore_move_events() {
        let mut handler = TapHandler::default();
        let down_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let move_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchMove);
        let up_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_event), None);
        assert_eq!(handler.process_user_input_event(&move_event), None);
        let tap_event = handler.process_user_input_event(&up_event);
        assert_eq!(
            tap_event,
            Some(TapEvent {
                touch_event: get_touch_event(up_event),
                action: TapAction::TapComplete
            })
        );
    }

    #[test]
    fn test_tap_handler_up_without_down() {
        let mut handler = TapHandler::default();
        let up_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&up_event), None);
    }

    #[test]
    fn test_tap_handler_raw_event_clears_state() {
        let mut handler = TapHandler::default();
        let down_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let event_type = RawInputEventType::TouchEnd;
        let raw_up_event = UserInputEvent::RawUserInputEvent(create_raw_user_input(1, event_type));

        handler.process_user_input_event(&down_event);
        assert!(handler.start_touches.contains_key(&1));

        assert_eq!(handler.process_user_input_event(&raw_up_event), None);
        assert!(!handler.start_touches.contains_key(&1));
    }

    #[test]
    fn test_tap_handler_ignore_other_raw_events() {
        let mut handler = TapHandler::default();
        let event_type = RawInputEventType::TouchMove;
        let raw_move_event =
            UserInputEvent::RawUserInputEvent(create_raw_user_input(1, event_type));

        assert_eq!(handler.process_user_input_event(&raw_move_event), None);
    }

    #[test]
    fn test_tap_handler_multiple_taps() {
        let mut handler = TapHandler::default();
        let down_1 = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let down_2 = create_user_input_touch_event("node2", 2, RawInputEventType::TouchStart);
        let up_1 = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);
        let up_2 = create_user_input_touch_event("node2", 2, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_1), None);
        assert_eq!(handler.process_user_input_event(&down_2), None);

        let tap_1 = handler.process_user_input_event(&up_1);
        assert_eq!(
            tap_1,
            Some(TapEvent { touch_event: get_touch_event(up_1), action: TapAction::TapComplete })
        );

        let tap_2 = handler.process_user_input_event(&up_2);
        assert_eq!(
            tap_2,
            Some(TapEvent { touch_event: get_touch_event(up_2), action: TapAction::TapComplete })
        );
    }

    #[test]
    fn test_tap_event_node_id() {
        let up_event = create_user_input_touch_event("node1", 1, RawInputEventType::TouchEnd);
        let tap_event =
            TapEvent { touch_event: get_touch_event(up_event), action: TapAction::TapComplete };
        assert_eq!(tap_event.node_id(), "node1");
    }

    #[test]
    fn test_tap_handler_ignore_key_event() {
        let mut handler = TapHandler::default();
        let key_event = UserInputEvent::KeyEvent(crate::user_input::KeyEvent {
            code: crate::user_input::key_code::KeyCode::Other(0),
            action: crate::user_input::KeyAction::Press,
        });
        assert_eq!(handler.process_user_input_event(&key_event), None);
    }

    #[test]
    fn test_tap_handler_double_down_same_pointer() {
        let mut handler = TapHandler::default();
        let down_1 = create_user_input_touch_event("node1", 1, RawInputEventType::TouchStart);
        let down_2 = create_user_input_touch_event("node2", 1, RawInputEventType::TouchStart);
        let up_event = create_user_input_touch_event("node2", 1, RawInputEventType::TouchEnd);

        assert_eq!(handler.process_user_input_event(&down_1), None);
        // The second down event should overwrite the first one.
        assert_eq!(handler.process_user_input_event(&down_2), None);

        let tap_event = handler.process_user_input_event(&up_event);
        assert_eq!(
            tap_event,
            Some(TapEvent {
                touch_event: get_touch_event(up_event),
                action: TapAction::TapComplete
            })
        );
    }
}
