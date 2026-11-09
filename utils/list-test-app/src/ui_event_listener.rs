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

use crate::actions::TelltaleAction;
use har_platform_api::looper::{HandleEventStatus, UiEventListener};
use har_platform_api::user_input::tap::{TapAction, TapEvent, TapHandler};
use har_platform_api::user_input::UserInputEvent;
use harry::reducer::Actions;
use log::{info, warn};
use std::sync::mpsc::Sender;

/// A simple event listener to turn user inputs into actions.
#[derive(Debug)]
pub struct UiListener {
    actions: Sender<Actions<TelltaleAction>>,
    tap_handler: TapHandler,
}

impl UiListener {
    /// Crates a new instance.
    /// - `actions`: The channel to send actions.
    #[tracing::instrument]
    pub fn new(actions: Sender<Actions<TelltaleAction>>) -> Self {
        Self { actions, tap_handler: TapHandler::default() }
    }
}

impl UiEventListener for UiListener {
    #[tracing::instrument]
    fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
        let tap_event = self.tap_handler.process_user_input_event(&event);
        info!("UI tap event: {:?}, for {event:?}", tap_event);
        match tap_event {
            Some(TapEvent { action, touch_event }) => {
                if TapAction::TapComplete == action {
                    let action = match touch_event.node_id.as_str() {
                        "add1" => Some(TelltaleAction::AddTelltale { list_num: 1u8 }),
                        "add2" => Some(TelltaleAction::AddTelltale { list_num: 2u8 }),
                        "add3" => Some(TelltaleAction::AddTelltale { list_num: 3u8 }),
                        "add4" => Some(TelltaleAction::AddTelltale { list_num: 4u8 }),
                        "add5" => Some(TelltaleAction::AddTelltale { list_num: 5u8 }),
                        "add6" => Some(TelltaleAction::AddTelltale { list_num: 6u8 }),
                        "reset_button" => Some(TelltaleAction::ResetTelltales),
                        node_id => {
                            log::warn!("Not sending action. Event from: {node_id:?}");
                            None
                        }
                    };
                    if let Some(action) = action {
                        if let Err(err) = self.actions.send(Actions::CustomAction(action)) {
                            log::warn!("Cannot send action: {:?}", err);
                        }
                    }
                }
            }
            other => {
                info!("Other event received: {other:?}");
            }
        }
        HandleEventStatus::Consumed
    }
}
