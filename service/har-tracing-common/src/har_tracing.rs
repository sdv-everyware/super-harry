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

use log::warn;
use sdv_tracing::try_init_tracing;
use std::fmt;

/// Error Types for HAR Tracing.
#[derive(Debug)]
pub enum HarTracingError {
    /// Error during tracing initialization.
    InitError(String),
}

impl fmt::Display for HarTracingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            HarTracingError::InitError(err) => write!(f, "Tracing initialization failed: {err}"),
        }
    }
}

/// HAR Tracing utilities.
pub trait HarTracing {
    /// Initialize SDV Tracing
    fn init_har_tracing(&self) -> Result<(), HarTracingError> {
        if let Err(err) = try_init_tracing() {
            let error_message = format!("Failed to init tracing: {err}");
            warn!("{error_message}");
            Err(HarTracingError::InitError(error_message))?;
        }
        Ok(())
    }
}
