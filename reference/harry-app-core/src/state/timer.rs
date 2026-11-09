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
use harry::reducer::Actions;
use log::warn;
use std::fmt::{Debug, Formatter};
use std::sync::mpsc::Sender;
use std::time::Duration;
use task_scheduler::{TaskGuard, TaskScheduler};

/// Sends actions delayed.
pub struct DelayedActions {
    timer: TaskScheduler,
    sender: Sender<Actions<CustomActions>>,
}

impl Debug for DelayedActions {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("DelayedActions")
    }
}

impl DelayedActions {
    /// Creates a new instance.
    /// The sender channel needs to be set after creation.
    /// - `timer`: The timer instance to use
    ///  - `sender`: The sender for actions.
    pub fn new(timer: TaskScheduler, sender: Sender<Actions<CustomActions>>) -> Self {
        Self { timer, sender }
    }

    /// Schedules an action to be sent later.
    /// - `action`: The delayed action to send
    /// - `delay`: The delay for the action
    /// - returns: a guard object for the action, which if dropped will cancel the scheduled action.
    pub fn send_action_delayed<FN: 'static + Send + Fn() -> Actions<CustomActions>>(
        &self,
        get_action: FN,
        delay: Duration,
    ) -> DelayedActionRequest {
        let sender = self.sender.clone();
        DelayedActionRequest(self.timer.schedule_with_delay(
            chrono::Duration::from_std(delay).unwrap(),
            move || {
                // Error must be ignored. See timer doc:
                // Failures
                // Any failure in cb will scheduler thread and progressively contaminate
                // the Timer and the calling thread itself. You have been warned.
                if let Err(err) = sender.send(get_action()) {
                    warn!("App timer could send event: {:?}", err);
                }
            },
        ))
    }
}

/// A request for a delayed action.
#[derive(Clone)]
#[allow(unused)]
pub struct DelayedActionRequest(TaskGuard);

impl Debug for DelayedActionRequest {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        f.write_str("DelayedActionRequest")
    }
}
