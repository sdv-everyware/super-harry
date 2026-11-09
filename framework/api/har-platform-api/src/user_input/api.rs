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

use crate::looper::DisplayId;
use crate::user_input::key_code::KeyCode;

/// Represents a generic key event
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub struct KeyEvent {
    /// The code of the key
    pub code: KeyCode,
    /// The action (press, release)
    pub action: KeyAction,
}

/// Represent a key action.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum KeyAction {
    /// Key is pressed down
    Press,
    /// Key is released.
    Release,
}

/// Specific types of raw input events.
#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub enum RawInputEventType {
    /// A touch event started.
    TouchStart,
    /// A touch event is moving.
    TouchMove,
    /// A touch event ended.
    TouchEnd,
    /// A mouse button was pressed.
    MouseDown,
    /// A mouse button was released.
    MouseUp,
    /// The mouse was moved.
    MouseMove,
    // Add other specific types as needed
}

/// Represents a raw user input event, primarily for touch and pointer interactions.
/// This structure will be used to convey detailed information about the input
/// before it's processed into a more specific `UserInputEvent` or an action.
// TODO: Rename to RawPointerEvent
#[derive(Debug, Clone, PartialEq)]
pub struct RawUserInputEvent {
    /// Identifier for the display where the event occurred.
    pub display_id: DisplayId,
    /// The x-coordinate of the event.
    pub x: f64,
    /// The y-coordinate of the event.
    pub y: f64,
    /// Type of the raw event.
    pub event_type: RawInputEventType,
    /// Optional identifier for the pointer (e.g., for multi-touch scenarios).
    pub pointer_id: Option<u64>,
}

/// Represents a processed touch event, e.g., a tap or click.
/// It contains the original raw event that triggered this processed event.
#[derive(Debug, Clone, PartialEq)]
pub struct TouchEvent {
    /// The raw user input event that was processed into this TouchEvent (e.g., a TouchEnd).
    pub triggering_event: RawUserInputEvent,
    /// Node ID that was interacted with.
    pub node_id: String,
}

/// Enum representing different types of user input events.
/// Now includes TouchEvent.
#[derive(Debug, Clone, PartialEq)]
pub enum UserInputEvent {
    /// Toggles the debug mode.
    ToggleDebugMode,

    /// A key event.
    KeyEvent(KeyEvent),
    /// A touch event.
    TouchEvent(TouchEvent),
    /// A raw user input event.
    RawUserInputEvent(RawUserInputEvent),
}
