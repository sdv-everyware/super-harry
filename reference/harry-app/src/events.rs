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

use har_platform_api::looper::{DisplayId, HandleEventStatus, UiEventListener};
use har_platform_api::user_input::UserInputEvent;
use harry::reducer::Actions;
use harry_app_core::state::actions::{ContainerSize, CustomActions};
use harry_app_core::user_input::UserInputEventHandler;
use std::cell::RefCell;
use std::sync::mpsc::Sender;

/// This is used to handle user input events on the application side.
/// This implementation decides if an event is handled or not.
///
/// This is a simple example of how to use the `EventHandler` trait.
pub struct AppUiEventListener {
    tx: Sender<Actions<CustomActions>>,
    user_input_handlers: RefCell<Vec<Box<dyn UserInputEventHandler>>>,
}

impl UiEventListener for AppUiEventListener {
    fn handle_event(&mut self, event: UserInputEvent) -> HandleEventStatus {
        let action = self
            .user_input_handlers
            .borrow_mut()
            .iter_mut()
            .find_map(|handler| handler.process_user_input_event(event.clone()))
            .map(Actions::CustomAction);

        if let Some(action) = action {
            // We don't care if sending the message succeeded.
            let _ = self.tx.send(action);
            HandleEventStatus::Consumed
        } else {
            HandleEventStatus::NotConsumed
        }
    }

    fn handle_container_size_change(&self, display_id: DisplayId, width: u32, height: u32) {
        if let Err(err) = self.tx.send(Actions::CustomAction(CustomActions::ContainerSizeChanged(
            display_id,
            ContainerSize { width, height },
        ))) {
            log::debug!("Error sending container size update: {:?}", err);
        }
    }
}

impl AppUiEventListener {
    pub fn new(
        tx: Sender<Actions<CustomActions>>,
        // TODO: key handler needs to be generalized. make it an app event handler that can convert key and other events to actions.
        user_input_handlers: Vec<Box<dyn UserInputEventHandler>>,
    ) -> Self {
        Self { tx, user_input_handlers: RefCell::new(user_input_handlers) }
    }
}
