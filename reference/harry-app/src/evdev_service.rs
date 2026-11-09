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

use crate::services::RunningService;
use har_platform_api::looper::DisplayId;
use har_user_input_evdev::EvdevService;
use harry::reducer::{Actions, InputDispatcherCallback};
use harry_app_core::{configuration::HarryAppOptions, state::actions::CustomActions};
use std::{sync::mpsc::Sender, thread::JoinHandle};

/// A trait for services that can be stopped and returns a list of join handles.
pub trait StopHandle {
    /// Stops the service.
    fn stop(self) -> Vec<JoinHandle<()>>;
}

impl StopHandle for EvdevService {
    fn stop(self) -> Vec<JoinHandle<()>> {
        self.stop()
    }
}

/// A wrapper around the `EvdevService` that implements the `RunningService` trait.
pub(crate) struct EvdevRunningService<T: StopHandle>(pub(crate) T);

impl<T: StopHandle + Send> RunningService for EvdevRunningService<T> {
    fn stop(self: Box<Self>) -> Result<(), String> {
        let handles = self.0.stop();
        let errors: Vec<_> = handles
            .into_iter()
            .map(|h| h.join())
            .filter_map(|res| res.err())
            .map(|err| format!("{:?}", err))
            .collect();

        if errors.is_empty() {
            Ok(())
        } else {
            Err(format!("Error stopping Evdev service: {:?}", errors))
        }
    }
}

/// Creates a user input service that uses the evdev backend.
pub(crate) fn create_user_input_service_evdev(
    options: &HarryAppOptions,
    actions_tx: Sender<Actions<CustomActions>>,
) -> Option<Box<dyn RunningService>> {
    create_evdev_service(options, actions_tx)
        .map(|service| Box::new(EvdevRunningService(service)) as Box<dyn RunningService>)
}

fn create_evdev_service(
    options: &HarryAppOptions,
    actions_tx: Sender<Actions<CustomActions>>,
) -> Option<EvdevService> {
    let callback = InputDispatcherCallback::new(actions_tx);
    let devices_paths: Option<Vec<_>> = options
        .input_devices
        .as_ref()
        .map(|devices| devices.iter().map(|device| device.path.clone()).collect());

    match EvdevService::new(DisplayId::new(1), devices_paths, move |input| {
        callback.process_input(input)
    }) {
        Ok(evdev_service) => {
            log::info!("Was able to create the evdev service");
            Some(evdev_service)
        }
        Err(err) => {
            log::warn!("Error creating evdev: {err:?}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mockall::mock;
    use std::thread;

    mock! {
        pub EvdevService {
            pub fn stop(self) -> Vec<JoinHandle<()>>;
        }
    }

    impl StopHandle for MockEvdevService {
        fn stop(self) -> Vec<JoinHandle<()>> {
            self.stop()
        }
    }

    #[test]
    fn test_evdev_running_service_stop_ok() {
        let mut mock_evdev_service = MockEvdevService::new();
        mock_evdev_service.expect_stop().times(1).returning(|| vec![]);

        let service = EvdevRunningService(mock_evdev_service);
        let result = Box::new(service).stop();
        assert!(result.is_ok());
    }

    #[test]
    fn test_evdev_running_service_stop_with_error() {
        let mut mock_evdev_service = MockEvdevService::new();
        mock_evdev_service
            .expect_stop()
            .times(1)
            .returning(|| vec![thread::spawn(|| panic!("This error is expected"))]);

        let service = EvdevRunningService(mock_evdev_service);
        let result = Box::new(service).stop();
        assert!(result.is_err());
    }
}
