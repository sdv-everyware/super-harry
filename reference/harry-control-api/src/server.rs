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

use crate::DataCallback;

/// A trait for services.
pub trait DataService<CallbackType: DataCallback> {
    /// Starts the service.
    ///
    /// # Arguments
    ///
    /// * `callback` - A callback handler that implements `DataCallback`.
    ///
    /// # Returns
    ///
    /// * A `JoinHandle` for the thread running the service.
    fn start(self, callback: CallbackType) -> Result<Box<dyn ServiceToken>, String>;
}

/// A token representing a running service.
///
/// This trait allows checking the status of a service.
pub trait ServiceToken: Send {
    /// Checks the status of the service.
    ///
    /// # Returns
    ///
    /// * `Ok(ServiceStatus)` if the status could be determined.
    /// * `Err(String)` if there was an error checking the status.
    fn check_status(&mut self) -> Result<ServiceStatus, String>;
}

/// The status of a service.
#[derive(Clone, Debug)]
pub enum ServiceStatus {
    /// The service is currently running.
    Running,
    /// The service has completed its execution.
    Completed,
}
