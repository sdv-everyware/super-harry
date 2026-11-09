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

use crate::time_provider::TimeProvider;
use std::fmt::Debug;
use std::sync::atomic::AtomicBool;
use std::sync::atomic::Ordering;
use std::sync::Arc;
use std::time::Duration;

/// Token used to measure latency from creation until it is explicitly resolved.
/// The tokens rely on resolution being done by the use case, and hence it is allowing for
/// the caller to make decisions as to if/when resolution of the token is relevant.
pub struct ResolveLatencyToken {
    resolution_fn: Box<dyn Fn(Duration) + Send + Sync>,
    time_provider: Arc<TimeProvider>,
    start_time: Duration,
    is_resolved: AtomicBool,
}

impl ResolveLatencyToken {
    /// Creates a new ResolutionToken.
    pub(crate) fn new(
        time_provider: Arc<TimeProvider>,
        resolution_fn: impl Fn(Duration) + Send + Sync + 'static,
    ) -> Self {
        let start_time = time_provider.elapsed();
        ResolveLatencyToken {
            resolution_fn: Box::new(resolution_fn),
            time_provider,
            start_time,
            is_resolved: AtomicBool::new(false),
        }
    }

    /// Public interface to consume and resolve the token.
    pub fn resolve(self) {
        self.resolve_internal();
    }

    /// Internal resolution function, allowing re-use via composition (see drop_token).
    pub(crate) fn resolve_internal(&self) {
        if self.is_resolved.swap(true, Ordering::Relaxed) {
            // NOTE: In the initial scope of this struct, this is technically redundant as the
            // public interface consumes the object when resolving, but it's here as a guard for
            // potential future use-cases.
            return;
        }
        let Some(latency) = self.time_provider.elapsed().checked_sub(self.start_time) else {
            log::error!("Error measuring latency, provided time has moved backwards");
            return;
        };
        (self.resolution_fn)(latency);
    }
}

impl Debug for ResolveLatencyToken {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("ResolutionToken")
            .field("start_time", &self.start_time)
            .field("is_resolved", &self.is_resolved.load(Ordering::Relaxed))
            .finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::monitoring_error::MonitoringError;
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;

    #[test]
    fn resolution_token_calls_provided_resolution_fn_with_elapsed_time_at_resolve(
    ) -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let resolved_millis = Arc::new(AtomicU64::new(0));
        let resolved_millis_ref = Arc::clone(&resolved_millis);
        time_provider.progress_time(Duration::from_millis(300));

        let resolution_token =
            ResolveLatencyToken::new(Arc::clone(&time_provider), move |measured_time| {
                resolved_millis_ref.store(measured_time.as_millis() as u64, Ordering::Relaxed);
            });

        time_provider.progress_time(Duration::from_millis(500));

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 0);

        resolution_token.resolve();

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 500);
        Ok(())
    }

    #[test]
    fn resolution_token_internally_resolved_twice_only_reports_latency_once(
    ) -> Result<(), MonitoringError> {
        let time_provider = Arc::new(TimeProvider::new());
        let resolved_millis = Arc::new(AtomicU64::new(0));
        let resolved_millis_ref = Arc::clone(&resolved_millis);

        let resolution_token =
            ResolveLatencyToken::new(Arc::clone(&time_provider), move |measured_time| {
                resolved_millis_ref.store(measured_time.as_millis() as u64, Ordering::Relaxed);
            });

        time_provider.progress_time(Duration::from_millis(500));

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 0);

        resolution_token.resolve_internal();
        resolution_token.resolve();

        assert_eq!(resolved_millis.load(Ordering::Relaxed), 500);
        Ok(())
    }
}
