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

use crate::ui_model::HarUiModel;
use customizations::UpdatePolicy;
use std::sync::mpsc::Sender;
use std::time::Duration;
use task_scheduler::{TaskGuard, TaskScheduler};

/// Presenter converts from application state to presentation State.
pub trait Presenter<AppState, UiModel: HarUiModel> {
    /// Update the presentation state from app state.
    fn present(model: &mut UiModel, state: &AppState);
}

/// A timer that UI update requests at a later time
pub struct UiUpdateRequestTimer<T> {
    timer: TaskScheduler,
    sender: Sender<T>,
    guards: Vec<TaskGuard>,
}

impl<T: 'static + Send> UiUpdateRequestTimer<T> {
    /// Creates a new `UiUpdateRequestTimer`.
    pub fn new(timer: TaskScheduler, update_actions: Sender<T>) -> Self {
        UiUpdateRequestTimer { timer, sender: update_actions, guards: Vec::new() }
    }

    /// Requests updates after a duration.
    pub fn request_update_delayed<FN: 'static + Send + Fn() -> T>(
        &mut self,
        delay: Duration,
        get_action: FN,
    ) {
        self.guards.clear();
        let sender = self.sender.clone();
        let guard =
            self.timer.schedule_with_delay(chrono::Duration::from_std(delay).unwrap(), move || {
                // Must be ignored. See timer doc.'
                let _ignored = sender.send(get_action());
            });
        self.guards.push(guard);
    }

    /// Requests an update based on the update_policy
    pub fn request_update<FN: 'static + Send + Fn() -> T>(
        &mut self,
        update_policy: UpdatePolicy,
        get_action: FN,
    ) {
        match update_policy {
            UpdatePolicy::Finished => {
                // no op
            }
            UpdatePolicy::UpdateInMillis(millis) => {
                self.request_update_delayed(millis, get_action);
            }
            UpdatePolicy::NextFrame => {
                self.request_update_delayed(Duration::from_millis(0), get_action);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;
    use std::thread;

    #[test]
    fn test_ui_update_request_timer_delayed() {
        let scheduler = TaskScheduler::default();
        let (tx, rx) = mpsc::channel();
        let mut timer = UiUpdateRequestTimer::new(scheduler, tx);
        timer.request_update_delayed(Duration::from_millis(10), || "test");
        thread::sleep(Duration::from_millis(20));
        thread::sleep(Duration::from_millis(20));
        assert_eq!(rx.try_recv().unwrap(), "test");
    }

    #[test]
    fn test_ui_update_request_timer_finished() {
        let scheduler = TaskScheduler::default();
        let (tx, rx) = mpsc::channel();
        let mut timer = UiUpdateRequestTimer::new(scheduler, tx);
        timer.request_update(UpdatePolicy::Finished, || "test");
        assert!(rx.try_recv().is_err());
    }

    #[test]
    fn test_ui_update_request_timer_next_frame() {
        let scheduler = TaskScheduler::default();
        let (tx, rx) = mpsc::channel();
        let mut timer = UiUpdateRequestTimer::new(scheduler, tx);
        timer.request_update(UpdatePolicy::NextFrame, || "test");
        thread::sleep(Duration::from_millis(10));
        thread::sleep(Duration::from_millis(20));
        assert_eq!(rx.try_recv().unwrap(), "test");
    }
}
