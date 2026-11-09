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

use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

use crate::latency_tokens::resolution_token::ResolveLatencyToken;
use crate::time_provider::TimeProvider;

/// Token used to measure latency which automatically resolves and reports elapsed duration when dropped.
/// This is designed to simplify measuring lifetime of an object, e.g. an event in processing.
#[derive(Debug)]
pub struct DropLatencyToken {
    inner_token: ResolveLatencyToken,
    resolution_prevented: AtomicBool,
}

impl DropLatencyToken {
    /// Creates a new DropToken.
    pub(crate) fn new(
        time_provider: Arc<TimeProvider>,
        resolution_fn: impl Fn(Duration) + Send + Sync + 'static,
    ) -> Self {
        DropLatencyToken {
            inner_token: ResolveLatencyToken::new(time_provider, resolution_fn),
            resolution_prevented: AtomicBool::new(false),
        }
    }

    /// Prevents a created token from resolving, skipping to report its latency.
    pub fn prevent_resolution(&self) {
        self.resolution_prevented.store(true, Ordering::Relaxed);
    }
}

impl Drop for DropLatencyToken {
    fn drop(&mut self) {
        if !self.resolution_prevented.load(Ordering::Relaxed) {
            self.inner_token.resolve_internal();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitoring_error::MonitoringError;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

    #[test]
    fn drop_token_calls_provided_resolution_fn_with_elapsed_time_at_drop(
    ) -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let resolved_millis = Arc::new(AtomicU64::new(0));
        let resolved_millis_ref = Arc::clone(&resolved_millis);

        {
            let _drop_token =
                DropLatencyToken::new(Arc::clone(&time_provider), move |measured_time| {
                    resolved_millis_ref.store(measured_time.as_millis() as u64, Ordering::Relaxed);
                });

            assert_eq!(resolved_millis.load(Ordering::Relaxed), 0);

            time_provider.progress_time(Duration::from_millis(500));
        } // Closure ends and token is dropped.

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 500);
        Ok(())
    }

    #[test]
    fn drop_token_with_prevented_resolution_does_not_call_resolve_function(
    ) -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let resolved_millis = Arc::new(AtomicU64::new(0));
        let resolved_millis_ref = Arc::clone(&resolved_millis);

        {
            let drop_token =
                DropLatencyToken::new(Arc::clone(&time_provider), move |measured_time| {
                    resolved_millis_ref.store(measured_time.as_millis() as u64, Ordering::Relaxed);
                });

            assert_eq!(resolved_millis.load(Ordering::Relaxed), 0);

            // This prevents the drop-resolution from being executed.
            drop_token.prevent_resolution();
            time_provider.progress_time(Duration::from_millis(500));
        } // Closure ends and token is dropped.

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 0);
        Ok(())
    }
}
