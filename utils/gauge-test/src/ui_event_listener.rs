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

use crate::actions::TestAction;
use har_platform_api::looper::{HandleEventStatus, UiEventListener};
use har_platform_api::user_input::key_code::KeyCode;
use har_platform_api::user_input::{KeyAction, KeyEvent, UserInputEvent};
use harry::reducer::Actions;
use log::{info, warn};
use std::sync::mpsc::Sender;

/// A simple event listener to turn user inputs into actions.
#[derive(Debug)]
pub struct UiListener {
    actions: Sender<Actions<TestAction>>,
    cancellation_tx: Sender<()>,
}

impl UiListener {
    /// Crates a new instance.
    /// - `actions`: The channel to send actions.
    pub fn new(actions: Sender<Actions<TestAction>>, cancellation_tx: Sender<()>) -> Self {
        Self { actions, cancellation_tx }
    }
}

impl UiEventListener for UiListener {
    fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
        info!("UI Event: {:?}", event);
        if let UserInputEvent::KeyEvent(KeyEvent { code, action: KeyAction::Press }) = event {
            let action = match code {
                KeyCode::Up => Some(Actions::CustomAction(TestAction::IncreaseMeterValue)),
                KeyCode::Down => Some(Actions::CustomAction(TestAction::DecreaseMeterValue)),
                KeyCode::Key0 => Some(Actions::CustomAction(TestAction::SetMeterValue(0.0))),
                other => {
                    warn!("Unhandled key press: '{:?}'", other);
                    None
                }
            };

            // Send the action if it exists
            if let Some(action) = action {
                info!("Sending action: {:?}", action);
                if let Err(err) = self.actions.send(action) {
                    warn!("Error sending action: {:?}", err);
                } else {
                    info!("Manual action sent. Canceling demo.");
                    // Dropping cancellation token to cancel.
                    let _ = self.cancellation_tx.send(());
                }
            }
        }
        HandleEventStatus::Consumed
    }
}
