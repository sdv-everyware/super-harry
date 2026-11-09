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

//! Utility to get current time, allowing time to be mocked in unit tests.

#[cfg(not(test))]
pub use real_time::RealTimeProvider as TimeProvider;

#[cfg(test)]
pub use fake_time::FakeTimeProvider as TimeProvider;

#[cfg(not(test))]
mod real_time {
    use std::time::Duration;
    use std::time::Instant;

    /// Provider for real time using the default Rust Instant monotonic clock.
    #[derive(Debug)]
    pub struct RealTimeProvider {
        start_time: Instant,
    }

    impl Default for RealTimeProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    impl RealTimeProvider {
        pub fn new() -> Self {
            RealTimeProvider { start_time: Instant::now() }
        }

        pub fn elapsed(&self) -> Duration {
            self.start_time.elapsed()
        }
    }
}

#[cfg(test)]
mod fake_time {
    use std::sync::atomic::AtomicU64;
    use std::sync::atomic::Ordering;
    use std::time::Duration;

    /// Provider for fake time used in testing, where time only progresses through calls
    /// to the `progress_time(Duration)` function.
    #[derive(Debug)]
    pub struct FakeTimeProvider {
        elapsed_millis: AtomicU64,
    }

    impl Default for FakeTimeProvider {
        fn default() -> Self {
            Self::new()
        }
    }

    impl FakeTimeProvider {
        pub fn new() -> Self {
            FakeTimeProvider { elapsed_millis: AtomicU64::new(0) }
        }

        pub fn elapsed(&self) -> Duration {
            Duration::from_millis(self.elapsed_millis.load(Ordering::Relaxed))
        }

        pub fn progress_time(&self, duration: Duration) {
            self.elapsed_millis.fetch_add(duration.as_millis() as u64, Ordering::Relaxed);
        }
    }

    #[cfg(test)]
    mod fake_time_tests {
        use super::*;

        #[test]
        fn test_fake_time_provider_new() {
            let provider = FakeTimeProvider::new();
            assert_eq!(provider.elapsed(), Duration::from_millis(0));
        }

        #[test]
        fn test_fake_time_provider_default() {
            let provider: FakeTimeProvider = Default::default();
            assert_eq!(provider.elapsed(), Duration::from_millis(0));
        }

        #[test]
        fn test_fake_time_provider_progress_time() {
            let provider = FakeTimeProvider::new();
            provider.progress_time(Duration::from_secs(1));
            assert_eq!(provider.elapsed(), Duration::from_secs(1));
            provider.progress_time(Duration::from_millis(500));
            assert_eq!(provider.elapsed(), Duration::from_millis(1500));
        }
    }
}
