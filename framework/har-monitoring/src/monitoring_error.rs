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

use std::sync::PoisonError;

/// Custom error type for the monitoring module.
#[derive(Debug)]
pub struct MonitoringError {
    #[allow(unused)] // Field is used through Debug print.
    message: String,
}

impl From<&str> for MonitoringError {
    fn from(value: &str) -> Self {
        MonitoringError { message: value.into() }
    }
}

impl From<String> for MonitoringError {
    fn from(value: String) -> Self {
        MonitoringError { message: value }
    }
}

impl<T> From<PoisonError<T>> for MonitoringError {
    fn from(value: PoisonError<T>) -> Self {
        MonitoringError { message: format!("Mutex Poison Error. Err: {}", value) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn test_from_str() {
        let error: MonitoringError = "test error str".into();
        assert_eq!(error.message, "test error str");
    }

    #[test]
    fn test_from_string() {
        let error_string = "test error string".to_string();
        let error: MonitoringError = error_string.clone().into();
        assert_eq!(error.message, error_string);
    }

    #[test]
    fn test_from_poison_error() {
        let (tx, rx) = mpsc::channel::<()>();
        std::thread::spawn(move || {
            let _lock = tx;
            panic!(); // Induce panic
        });
        match rx.recv() {
            Ok(_) => (),
            Err(e) => {
                let poison_error = PoisonError::new(e);
                let monitoring_error: MonitoringError = poison_error.into();
                assert!(monitoring_error.message.starts_with("Mutex Poison Error. Err:"));
            }
        }
    }
}
